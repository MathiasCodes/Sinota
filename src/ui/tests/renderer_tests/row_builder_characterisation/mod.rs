//! Characterisation tests for the per-block row builders.
//!
//! These tests pin the current row output of the Single Page, Stream, and
//! backlinks paths for a representative block set (code block, table, quote
//! with attribution, inline image, heading with separators, nested children).
//! They guard the shared block row builder
//! (`src/ui/renderer/viewport/block_rows.rs`): the three paths must keep
//! rendering exactly as they did before it was introduced.
//!
//! Each row is rendered as one line of a textual snapshot covering kind,
//! depth, line index, code and table roles, quote kind, selection, parent
//! focus connectors, inline image placements, span ranges, and text.

use crate::core::commands::EditorMode;
use crate::core::commands::types::TableRowSelection;
use crate::core::config::{BorderStyle, SeparatorWidth, VisualConfig};
use crate::core::cursor::Cursor;
use crate::core::document::{BlockId, Document, PageKey};
use crate::core::format::FormatCache;
use crate::core::index::LinkIndex;
use crate::core::view_mode::{DateRange, SinglePageCursorContext};
use crate::render::viewport::Viewport;
use crate::render::wrap::WrapCache;
use crate::ui::renderer::{
    PageVisualRow, StreamVisualRow, SyntaxHighlightCache, ViewportRenderer, VisualRow,
};
use chrono::NaiveDate;

mod backlinks_tests;
mod page_tests;
mod stream_tests;

const WRAP_WIDTH: usize = 40;
const HOST_PAGE: &str = "Host";
const SOURCE_PAGE: &str = "Source";
const REF_PAGE: &str = "Ref";

/// Editor state the fixture is rendered in.
#[derive(Clone, Copy)]
pub(super) enum Scenario {
    /// Select mode with the code block subtree selected.
    SelectSubtree,
    /// Select mode with a table body row selected (active table frame).
    TableRowSelection,
    /// Edit mode with the cursor in the deepest nested block.
    EditNested,
}

/// Block ids of the representative tree.
pub(super) struct Fixture {
    pub doc: Document,
    pub root: BlockId,
    pub code: BlockId,
    pub table: BlockId,
    pub attribution: BlockId,
}

fn journal_date() -> NaiveDate {
    NaiveDate::from_ymd_opt(2025, 12, 21).unwrap()
}

/// Builds the representative block tree on `content_page`, linking the root to
/// `link_target`:
///
/// ```text
/// Root [[target]]
///   Code / ```rust / let x = 1; / ``` / After code
///     > Quote text
///       -- Author
///   ```sh / ls / ```
///     (empty block)
///   | A | B | table
///   Image ![Alt](assets/logo.png)
///   ## Heading
///     Under heading
/// ```
fn build_fixture(content_page: &str, host_page: Option<&str>, link_target: &str) -> Fixture {
    let mut doc = Document::new();
    let content_key = PageKey::from_name(content_page);
    doc.get_or_create_page(content_page.to_string());
    if let Some(host) = host_page {
        let host_key = PageKey::from_name(host);
        doc.get_or_create_page(host.to_string());
        let host_block = doc.create_block_with_text("Host content");
        doc.add_root_block_to_page(&host_key, host_block);
    }

    let root = doc.create_block_with_text(&format!("Root [[{link_target}]]"));
    doc.add_root_block_to_page(&content_key, root);

    let child = |doc: &mut Document, parent: BlockId, text: &str| {
        let id = doc.create_block_with_text(text);
        doc.set_parent(&id, Some(parent));
        id
    };

    let code = child(&mut doc, root, "Code\n```rust\nlet x = 1;\n```\nAfter code");
    let quote = child(&mut doc, code, "> Quote text");
    let attribution = child(&mut doc, quote, "-- Author");
    let code_only = child(&mut doc, root, "```sh\nls\n```");
    child(&mut doc, code_only, "");
    let table = child(&mut doc, root, "| A | B |\n|---|---|\n| 1 | 2 |");
    child(&mut doc, root, "Image ![Alt](assets/logo.png)");
    let heading = child(&mut doc, root, "## Heading");
    child(&mut doc, heading, "Under heading");

    Fixture {
        doc,
        root,
        code,
        table,
        attribution,
    }
}

fn editor_mode(scenario: Scenario, fixture: &Fixture) -> EditorMode {
    match scenario {
        Scenario::SelectSubtree => EditorMode::Select {
            selected_block: Some(fixture.code),
            multi_block_selection: None,
            table_row_selection: None,
        },
        Scenario::TableRowSelection => EditorMode::Select {
            selected_block: Some(fixture.table),
            multi_block_selection: None,
            table_row_selection: Some(TableRowSelection {
                table_start_offset: 0,
                anchor_row_index: 0,
                head_row_index: 0,
                source_page_key: None,
                source_block_id: None,
            }),
        },
        Scenario::EditNested => EditorMode::Edit {
            cursor: Cursor::new(fixture.attribution, 0),
            char_selection: None,
        },
    }
}

fn config() -> VisualConfig {
    let mut config = VisualConfig::test_default();
    config.page_header.enabled = false;
    config.code_block.border_style = BorderStyle::Rounded;
    config.code_block.show_line_numbers = true;
    config.table.enabled = true;
    config.table.outer_border = true;
    config.table.border_style = BorderStyle::Rounded;
    let h2 = &mut config.heading.h2;
    h2.above = 1;
    h2.below = 1;
    h2.separator_above.enabled = true;
    h2.separator_above.char = '=';
    h2.separator_above.width = SeparatorWidth::Full;
    h2.separator_below.enabled = true;
    h2.separator_below.char = '-';
    h2.separator_below.width = SeparatorWidth::Text;
    config
}

/// Runs `render` with a renderer configured for the fixture and scenario.
fn with_renderer<R>(
    fixture: &Fixture,
    scenario: Scenario,
    focus: BlockId,
    render: impl FnOnce(&mut ViewportRenderer<'_>) -> R,
) -> R {
    let editor_mode = editor_mode(scenario, fixture);
    let mut link_index = LinkIndex::new();
    link_index.rebuild_from_document(&fixture.doc);
    let mut wrap_cache = WrapCache::new();
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let mut viewport = Viewport::default();
    viewport.set_focus(focus);
    let config = config();
    let mut renderer = ViewportRenderer::new(
        &fixture.doc,
        &editor_mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        WRAP_WIDTH,
        &config,
        &link_index,
    );
    renderer.set_inline_images_active(true);
    renderer.set_inline_image_viewport_size((WRAP_WIDTH as u16, 6));
    render(&mut renderer)
}

/// Single Page view of a page containing the fixture tree.
pub(super) fn page_snapshot(scenario: Scenario) -> String {
    let fixture = build_fixture(HOST_PAGE, None, REF_PAGE);
    let host_key = PageKey::from_name(HOST_PAGE);
    let (rows, cursor, had_error) = with_renderer(&fixture, scenario, fixture.root, |renderer| {
        renderer.build_page_visual_rows(Some(&host_key))
    });
    assert!(!had_error);
    snapshot(cursor, rows.iter().map(page_row_line))
}

/// Journal stream of a single day containing the fixture tree.
pub(super) fn stream_snapshot(scenario: Scenario) -> String {
    let date = journal_date();
    let day_name = crate::core::journal::format_journal_filename(date);
    let fixture = build_fixture(&day_name, None, REF_PAGE);
    let (rows, cursor, had_error) = with_renderer(&fixture, scenario, fixture.root, |renderer| {
        let blocks = renderer.collect_journal_stream_blocks(&DateRange::single(date), true, date);
        renderer.build_stream_visual_rows(&blocks)
    });
    assert!(!had_error);
    snapshot(cursor, rows.iter().map(stream_row_line))
}

/// Single Page view of a host page whose backlinks section renders the
/// fixture tree from another page.
pub(super) fn backlinks_snapshot(scenario: Scenario) -> String {
    let fixture = build_fixture(SOURCE_PAGE, Some(HOST_PAGE), HOST_PAGE);
    let host_key = PageKey::from_name(HOST_PAGE);
    let focus = fixture
        .doc
        .get_page(&host_key)
        .and_then(|page| page.root_blocks.first().copied())
        .expect("host page should have a block");
    let (rows, cursor, had_error) = with_renderer(&fixture, scenario, focus, |renderer| {
        renderer.set_single_page_cursor_context(SinglePageCursorContext::Backlinks);
        renderer.build_page_visual_rows(Some(&host_key))
    });
    assert!(!had_error);
    snapshot(cursor, rows.iter().map(page_row_line))
}

fn snapshot(cursor: Option<(usize, usize)>, lines: impl Iterator<Item = String>) -> String {
    let mut out = format!("cursor={cursor:?}\n");
    for (index, line) in lines.enumerate() {
        out.push_str(&format!("{index:02} {line}\n"));
    }
    out
}

fn page_row_line(row: &PageVisualRow) -> String {
    match row {
        PageVisualRow::Content(row) => content_line(row),
        PageVisualRow::BacklinksHeader {
            text,
            is_section_header,
            ..
        } => format!("BacklinksHeader section={is_section_header} {text:?}"),
        PageVisualRow::StyledBacklinksHeader { text, .. } => {
            format!("StyledBacklinksHeader {text:?}")
        }
        PageVisualRow::BacklinksSpacing => "BacklinksSpacing".to_string(),
        PageVisualRow::PageHeader { text, .. } => format!("PageHeader {text:?}"),
        PageVisualRow::Property { text, .. } => format!("Property {text:?}"),
        PageVisualRow::PropertySeparator { text, .. } => format!("PropertySeparator {text:?}"),
    }
}

fn stream_row_line(row: &StreamVisualRow) -> String {
    match row {
        StreamVisualRow::Content(row) => content_line(row),
        StreamVisualRow::DateHeader { text, .. } => format!("DateHeader {text:?}"),
        StreamVisualRow::BacklinksHeader {
            text,
            is_section_header,
            ..
        } => format!("BacklinksHeader section={is_section_header} {text:?}"),
        StreamVisualRow::BacklinksSpacing => "BacklinksSpacing".to_string(),
    }
}

fn content_line(row: &VisualRow) -> String {
    let line = if row.line_index == usize::MAX {
        "-".to_string()
    } else {
        row.line_index.to_string()
    };
    let code = match &row.code_block_role {
        Some(role) => format!(
            "{role:?}/{}/{}/{}",
            row.code_block_language.as_deref().unwrap_or("-"),
            row.code_line_number
                .map_or_else(|| "-".to_string(), |n| n.to_string()),
            row.code_total_lines
                .map_or_else(|| "-".to_string(), |n| n.to_string()),
        ),
        None => "-".to_string(),
    };
    let table = row
        .table_row_role
        .map_or_else(|| "-".to_string(), |role| format!("{role:?}"));
    let connectors: Vec<String> = row
        .parent_focus_connector
        .iter()
        .map(|connector| {
            // `None`, `Vertical`, `Corner` abbreviated to their first letter.
            let kind = format!("{:?}", connector.kind);
            format!("{}{}", &kind[..1], connector.column)
        })
        .collect();
    let images: Vec<String> = row
        .inline_images
        .iter()
        .map(|image| {
            format!(
                "{}..{}:{}#{}/{}",
                image.start,
                image.end,
                image.target,
                image.group_row_offset,
                image.group_total_rows
            )
        })
        .collect();
    let spans: Vec<String> = row
        .spans
        .iter()
        .map(|span| format!("{}..{}", span.start, span.end))
        .collect();
    let text = if !row.text.is_empty() && row.text.trim().is_empty() {
        format!("<{} spaces>", row.text.len())
    } else {
        format!("{:?}", row.text)
    };
    format!(
        "{:?} d{} l{} code={} table={} quote={:?} sel={} coll={} conn=[{}] img=[{}] spans=[{}] {}",
        row.kind,
        row.depth,
        line,
        code,
        table,
        row.quote_kind,
        u8::from(row.selected),
        u8::from(row.prefix.text() == config().collapsed_bullet),
        connectors.join(","),
        images.join(","),
        spans.join(","),
        text,
    )
}

/// Compares a snapshot and prints the full actual output on mismatch.
pub(super) fn assert_snapshot(actual: &str, expected: &str) {
    if actual != expected {
        println!("---- actual snapshot ----\n{actual}---- end ----");
    }
    assert_eq!(actual, expected);
}
