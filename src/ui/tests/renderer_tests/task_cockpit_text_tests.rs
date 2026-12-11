// Task cockpit Task column text (spec/180-task-cockpit.md §3.4, TC-22).

use super::*;
use crate::core::config::DateHeaderColor;
use crate::core::view_mode::{
    TasksOverviewGrouping, TasksOverviewOptions, collect_tasks_overview_projection,
};

const VALID_TASK: &str = "TODO Review **plan**\nnote:: keep\ndue:: 2026-10-27\npriority:: high";
const PROBLEM_TASK: &str =
    "DOING Fix it\ndue:: 2026-02-30\npriority:: low\nPRIORITY:: low\nowner:: Ana";
const MALFORMED_TASK: &str = "TODO Call\ndue::2026-10-27\npriority::high";
/// A highlighted code block after a hidden property line, so its logical
/// line indices and display offsets differ between page and cockpit.
const CODE_TASK: &str =
    "TODO Build\ndue:: 2026-10-27\n```rust\nlet alpha = 1;\nfn beta() -> u8 { 2 }\n```";
const COCKPIT_WIDTH: usize = 100;

struct Fixture {
    doc: Document,
    page_key: PageKey,
    valid: BlockId,
    problem: BlockId,
    malformed: BlockId,
}

fn fixture() -> Fixture {
    let mut doc = Document::new();
    let page_key = PageKey::from_name("Work");
    doc.get_or_create_page("Work".to_string());
    let valid = doc.create_block_with_text(VALID_TASK);
    let problem = doc.create_block_with_text(PROBLEM_TASK);
    let malformed = doc.create_block_with_text(MALFORMED_TASK);
    for block in [valid, problem, malformed] {
        doc.add_root_block_to_page(&page_key, block);
    }
    Fixture {
        doc,
        page_key,
        valid,
        problem,
        malformed,
    }
}

fn config() -> VisualConfig {
    let mut config = VisualConfig::test_default();
    config.task_status.todo.text_color = DateHeaderColor::Named(Color::Cyan);
    config
}

struct Caches {
    wrap: WrapCache,
    format: FormatCache,
    highlight: SyntaxHighlightCache,
    viewport: Viewport,
}

impl Caches {
    fn new() -> Self {
        Self {
            wrap: WrapCache::new(),
            format: FormatCache::new(),
            highlight: SyntaxHighlightCache::new(),
            viewport: Viewport::default(),
        }
    }
}

const SELECT: EditorMode = EditorMode::Select {
    selected_block: None,
    multi_block_selection: None,
    table_row_selection: None,
};

fn content_rows(rows: &[PageVisualRow], block: BlockId) -> Vec<VisualRow> {
    rows.iter()
        .filter_map(|row| match row {
            PageVisualRow::Content(content) if content.block_id == block => Some(content.clone()),
            _ => None,
        })
        .collect()
}

fn texts(rows: &[VisualRow]) -> Vec<String> {
    rows.iter().map(|row| row.text.to_string()).collect()
}

fn cockpit_projection(doc: &Document) -> Vec<crate::core::view_mode::TasksOverviewProjectionRow> {
    collect_tasks_overview_projection(
        doc,
        TasksOverviewOptions {
            grouping: TasksOverviewGrouping::SourcePage,
            show_completed: false,
            reference_date: chrono::NaiveDate::from_ymd_opt(2026, 10, 26),
        },
    )
}

fn render_cockpit(
    doc: &Document,
    caches: &mut Caches,
    config: &VisualConfig,
) -> Vec<PageVisualRow> {
    render_cockpit_at(doc, caches, config, chrono::Utc::now())
}

fn render_cockpit_at(
    doc: &Document,
    caches: &mut Caches,
    config: &VisualConfig,
    now: chrono::DateTime<chrono::Utc>,
) -> Vec<PageVisualRow> {
    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        doc,
        &SELECT,
        &mut caches.wrap,
        &mut caches.format,
        &mut caches.highlight,
        &mut caches.viewport,
        COCKPIT_WIDTH,
        config,
        &link_index,
    );
    renderer.set_clock_for_tests(now);
    let projection = cockpit_projection(doc);
    let (rows, _, had_error) = renderer.build_tasks_overview_visual_rows("Tasks", &projection);
    assert!(!had_error);
    rows
}

/// Render the source page at `width`; the cockpit renders at [`COCKPIT_WIDTH`].
fn render_page(
    doc: &Document,
    page_key: &PageKey,
    caches: &mut Caches,
    config: &VisualConfig,
    width: usize,
) -> Vec<PageVisualRow> {
    render_page_in_mode(doc, page_key, caches, config, width, &SELECT).0
}

fn render_page_in_mode(
    doc: &Document,
    page_key: &PageKey,
    caches: &mut Caches,
    config: &VisualConfig,
    width: usize,
    mode: &EditorMode,
) -> (Vec<PageVisualRow>, Option<(usize, usize)>) {
    let link_index = crate::core::index::LinkIndex::new();
    let mut renderer = ViewportRenderer::new(
        doc,
        mode,
        &mut caches.wrap,
        &mut caches.format,
        &mut caches.highlight,
        &mut caches.viewport,
        width,
        config,
        &link_index,
    );
    renderer.set_clock_for_tests(
        chrono::DateTime::parse_from_rfc3339("2026-10-26T10:00:00Z")
            .unwrap()
            .to_utc(),
    );
    let (rows, cursor, had_error) = renderer.build_page_visual_rows(Some(page_key));
    assert!(!had_error);
    (rows, cursor)
}

/// The cockpit's Task column width, at which it wraps every task's text.
fn cockpit_task_width(doc: &Document, config: &VisualConfig) -> usize {
    let link_index = crate::core::index::LinkIndex::new();
    let mut caches = Caches::new();
    let mut renderer = ViewportRenderer::new(
        doc,
        &SELECT,
        &mut caches.wrap,
        &mut caches.format,
        &mut caches.highlight,
        &mut caches.viewport,
        COCKPIT_WIDTH,
        config,
        &link_index,
    );
    match renderer.cockpit_layout(&cockpit_projection(doc)) {
        crate::ui::renderer::CockpitLayout::Table(table) => table.task_width,
        layout => panic!("table layout expected: {layout:?}"),
    }
}

/// Row texts and spans of `block`, for exact output comparison.
fn snapshot(rows: &[PageVisualRow], block: BlockId) -> Vec<(String, Vec<VisualSpan>)> {
    content_rows(rows, block)
        .into_iter()
        .map(|row| (row.text.to_string(), row.spans))
        .collect()
}

#[test]
fn cockpit_task_text_omits_status_keyword_and_effective_property_lines() {
    let fixture = fixture();
    let config = config();
    let rows = render_cockpit(&fixture.doc, &mut Caches::new(), &config);

    let valid = content_rows(&rows, fixture.valid);
    assert_eq!(texts(&valid), vec!["Review plan", "note:: keep"]);
    // Inline formatting and the task-text colour still apply to the text.
    let first = &valid[0];
    assert!(first.spans.iter().any(|span| {
        span.style.add_modifier.contains(Modifier::BOLD)
            && &first.text[span.start..span.end] == "plan"
    }));
    assert!(
        first
            .spans
            .iter()
            .any(|span| span.start == 0 && span.style.fg == Some(Color::Cyan)),
        "{:?}",
        first.spans
    );
    assert!(valid.iter().all(|row| row.block_id == fixture.valid));
}

#[test]
fn source_page_renders_completed_duration_as_synthetic_row_without_mutation() {
    let mut doc = Document::new();
    let page_key = PageKey::from_name("Time");
    doc.get_or_create_page("Time".to_string());
    let block_id = doc.create_block_with_text(
        "DONE Review\ntime:: 2026-10-26T09:00:00+00:00 / 2026-10-26T09:30:00+00:00",
    );
    doc.add_root_block_to_page(&page_key, block_id);
    let original = doc.get_block(&block_id).unwrap().text.to_string();
    let mode = EditorMode::Select {
        selected_block: Some(block_id),
        multi_block_selection: None,
        table_row_selection: None,
    };
    let (rows, cursor_pos) =
        render_page_in_mode(&doc, &page_key, &mut Caches::new(), &config(), 80, &mode);
    let (cursor_row, _) = cursor_pos.expect("selection remains on source content");
    let PageVisualRow::Content(selected_row) = &rows[cursor_row] else {
        panic!("selection projected to non-content row");
    };
    assert_eq!(selected_row.block_id, block_id);
    assert_eq!(
        selected_row.kind,
        crate::ui::renderer::VisualRowKind::Content
    );
    assert!(selected_row.selected);
    let block_rows = content_rows(&rows, block_id);
    let derived = block_rows
        .iter()
        .find(|row| row.kind == crate::ui::renderer::VisualRowKind::DerivedDuration)
        .expect("derived duration row");
    assert_eq!(derived.text, "Duration: 30m");
    assert!(!derived.selected);
    assert_eq!(doc.get_block(&block_id).unwrap().text.to_string(), original);
    assert_eq!(doc.get_block(&block_id).unwrap().revision, 0);
}

#[test]
fn source_page_summarises_running_and_warns_on_malformed_time_data() {
    let mut doc = Document::new();
    let page_key = PageKey::from_name("Time");
    doc.get_or_create_page("Time".to_string());
    let running = doc.create_block_with_text("DOING Work\ntime:: 2026-10-26T09:30:00+00:00");
    let invalid = doc.create_block_with_text("Note\ntime:: broken");
    let note = doc.create_block_with_text("Note\ntime:: 2026-10-26T09:30:00+00:00");
    let paused = doc.create_block_with_text(
        "DOING Paused\ntime:: 2026-10-26T09:00:00+00:00 / 2026-10-26T09:30:00+00:00",
    );
    let future = doc.create_block_with_text("DOING Future\ntime:: 2026-10-26T10:30:00+00:00");
    let inconsistent =
        doc.create_block_with_text("TODO Bad state\ntime:: 2026-10-26T09:30:00+00:00");
    let partial = doc.create_block_with_text(
        "DONE Partial\ntime:: 2026-10-26T09:00:00+00:00 / 2026-10-26T09:30:00+00:00\ntime:: bad",
    );
    let zero = doc.create_block_with_text(
        "DONE Zero\ntime:: 2026-10-26T09:00:00+00:00 / 2026-10-26T09:00:00+00:00",
    );
    let ordinary_completed = doc.create_block_with_text(
        "Ordinary\ntime:: 2026-10-26T09:00:00+00:00 / 2026-10-26T09:30:00+00:00",
    );
    for id in [
        running,
        invalid,
        note,
        paused,
        future,
        inconsistent,
        partial,
        zero,
        ordinary_completed,
    ] {
        doc.add_root_block_to_page(&page_key, id);
    }
    let rows = render_page(&doc, &page_key, &mut Caches::new(), &config(), 80);
    let row_texts = |id| texts(&content_rows(&rows, id));
    assert!(
        row_texts(running)
            .iter()
            .any(|text| text == "Duration: > 30m")
    );
    assert!(
        row_texts(invalid)
            .iter()
            .any(|text| text == "Check time entries")
    );
    assert!(
        !row_texts(note)
            .iter()
            .any(|text| text.starts_with("Duration:"))
    );
    assert!(
        row_texts(paused)
            .iter()
            .any(|text| text == "Duration: || 30m")
    );
    for id in [future, inconsistent, partial] {
        let texts = row_texts(id);
        assert!(texts.iter().any(|text| text == "Check time entries"));
        assert!(!texts.iter().any(|text| text.starts_with("Duration:")));
    }
    assert!(row_texts(zero).iter().any(|text| text == "Duration: 0m"));
    assert!(
        row_texts(ordinary_completed)
            .iter()
            .any(|text| text == "Duration: 30m")
    );
}

#[test]
fn journal_stream_renders_derived_duration_without_selecting_it() {
    let mut doc = Document::new();
    let page_key = PageKey::from_name("2026_10_26");
    doc.get_or_create_page(page_key.as_str().to_string());
    let block_id = doc.create_block_with_text(
        "DONE Journal\ntime:: 2026-10-26T09:00:00+00:00 / 2026-10-26T09:30:00+00:00",
    );
    doc.add_root_block_to_page(&page_key, block_id);
    let link_index = crate::core::index::LinkIndex::new();
    let mut caches = Caches::new();
    let visual_config = config();
    let select_mode = EditorMode::Select {
        selected_block: Some(block_id),
        multi_block_selection: None,
        table_row_selection: None,
    };
    let mut renderer = ViewportRenderer::new(
        &doc,
        &select_mode,
        &mut caches.wrap,
        &mut caches.format,
        &mut caches.highlight,
        &mut caches.viewport,
        80,
        &visual_config,
        &link_index,
    );
    renderer.set_clock_for_tests(
        chrono::DateTime::parse_from_rfc3339("2026-10-26T10:00:00Z")
            .unwrap()
            .to_utc(),
    );
    let blocks = [crate::core::view_mode::StreamBlock::content_block(
        block_id,
        page_key,
        chrono::NaiveDate::from_ymd_opt(2026, 10, 26).unwrap(),
    )];
    let (rows, cursor_pos, had_error) = renderer.build_stream_visual_rows(&blocks);
    assert!(!had_error);
    let (row_index, _) = cursor_pos.expect("selection remains on source content");
    let StreamVisualRow::Content(selected_row) = &rows[row_index] else {
        panic!("selection projected to non-content row");
    };
    assert_eq!(selected_row.block_id, block_id);
    assert_eq!(
        selected_row.kind,
        crate::ui::renderer::VisualRowKind::Content
    );
    assert!(selected_row.selected);
    assert!(rows.iter().any(|row| matches!(row,
        StreamVisualRow::Content(content)
            if content.kind == crate::ui::renderer::VisualRowKind::DerivedDuration
                && content.text == "Duration: 30m"
                && !content.selected)));
}

#[test]
fn edit_cursor_on_raw_time_line_stays_on_content_row() {
    use crate::core::cursor::Cursor;

    let mut doc = Document::new();
    let page_key = PageKey::from_name("Time");
    doc.get_or_create_page("Time".to_string());
    let source = "DONE Review\ntime:: 2026-10-26T09:00:00+00:00 / 2026-10-26T09:30:00+00:00";
    let block_id = doc.create_block_with_text(source);
    doc.add_root_block_to_page(&page_key, block_id);
    let revision = doc.get_block(&block_id).unwrap().revision;
    let cursor = Cursor::new(block_id, source.find("time::").unwrap() + 3);
    let mode = EditorMode::Edit {
        cursor,
        char_selection: None,
    };
    let (rows, cursor_pos) =
        render_page_in_mode(&doc, &page_key, &mut Caches::new(), &config(), 80, &mode);
    let (row_index, _) = cursor_pos.expect("Edit cursor remains visible");
    let PageVisualRow::Content(cursor_row) = &rows[row_index] else {
        panic!("cursor projected to non-content row");
    };
    assert_eq!(cursor_row.block_id, block_id);
    assert_eq!(cursor_row.kind, crate::ui::renderer::VisualRowKind::Content);
    assert!(cursor_row.text.contains("time::"));
    assert!(
        content_rows(&rows, block_id)
            .iter()
            .any(|row| { row.kind == crate::ui::renderer::VisualRowKind::DerivedDuration })
    );
    assert_eq!(doc.get_block(&block_id).unwrap().text.to_string(), source);
    assert_eq!(doc.get_block(&block_id).unwrap().revision, revision);
}

#[test]
fn journal_stream_edit_cursor_stays_on_raw_time_content() {
    use crate::core::cursor::Cursor;

    let mut doc = Document::new();
    let page_key = PageKey::from_name("2026_10_26");
    doc.get_or_create_page(page_key.as_str().to_string());
    let source = "DONE Journal\ntime:: 2026-10-26T09:00:00+00:00 / 2026-10-26T09:30:00+00:00";
    let block_id = doc.create_block_with_text(source);
    doc.add_root_block_to_page(&page_key, block_id);
    let mode = EditorMode::Edit {
        cursor: Cursor::new(block_id, source.find("time::").unwrap() + 2),
        char_selection: None,
    };
    let link_index = crate::core::index::LinkIndex::new();
    let mut caches = Caches::new();
    let visual_config = config();
    let mut renderer = ViewportRenderer::new(
        &doc,
        &mode,
        &mut caches.wrap,
        &mut caches.format,
        &mut caches.highlight,
        &mut caches.viewport,
        80,
        &visual_config,
        &link_index,
    );
    renderer.set_clock_for_tests(
        chrono::DateTime::parse_from_rfc3339("2026-10-26T10:00:00Z")
            .unwrap()
            .to_utc(),
    );
    let blocks = [crate::core::view_mode::StreamBlock::content_block(
        block_id,
        page_key,
        chrono::NaiveDate::from_ymd_opt(2026, 10, 26).unwrap(),
    )];
    let (rows, cursor_pos, had_error) = renderer.build_stream_visual_rows(&blocks);
    assert!(!had_error);
    let (row_index, _) = cursor_pos.expect("Edit cursor remains visible in stream");
    let StreamVisualRow::Content(cursor_row) = &rows[row_index] else {
        panic!("stream cursor projected to non-content row");
    };
    assert_eq!(cursor_row.block_id, block_id);
    assert_eq!(cursor_row.kind, crate::ui::renderer::VisualRowKind::Content);
    assert!(cursor_row.text.contains("time::"));
}

#[test]
fn nested_duration_paints_indented_after_unclosed_fence_before_child() {
    let mut doc = Document::new();
    let page_key = PageKey::from_name("Time");
    doc.get_or_create_page("Time".to_string());
    let parent = doc.create_block_with_text(
        "DOING Parent\ntime:: 2026-10-26T09:00:00+00:00 / 2026-10-26T09:30:00+00:00\n```text\ntime:: malformed",
    );
    let child = doc.create_block_with_text("Child");
    let root = doc.create_block_with_text("Root");
    doc.get_block_mut(&root).unwrap().children.push(parent);
    doc.get_block_mut(&parent).unwrap().parent = Some(root);
    doc.get_block_mut(&parent).unwrap().children.push(child);
    doc.get_block_mut(&child).unwrap().parent = Some(parent);
    doc.add_root_block_to_page(&page_key, root);
    let mut visual_config = config();
    visual_config.indent_width = 3;
    let rows = render_page(&doc, &page_key, &mut Caches::new(), &visual_config, 14);
    let parent_positions: Vec<_> = rows
        .iter()
        .enumerate()
        .filter_map(|(index, row)| match row {
            PageVisualRow::Content(row) if row.block_id == parent => Some((index, row)),
            _ => None,
        })
        .collect();
    let child_index = rows
        .iter()
        .position(|row| matches!(row, PageVisualRow::Content(row) if row.block_id == child))
        .expect("child rendered");
    assert!(
        parent_positions
            .iter()
            .any(|(_, row)| row.text.contains("time::"))
    );
    let derived_positions: Vec<_> = parent_positions
        .iter()
        .filter(|(_, row)| row.kind == crate::ui::renderer::VisualRowKind::DerivedDuration)
        .map(|(index, _)| *index)
        .collect();
    assert!(!derived_positions.is_empty(), "derived duration rows");
    assert!(
        derived_positions[0] < child_index,
        "duration precedes child"
    );
    let widget = PageViewportWidget::new(rows.clone(), None, false, &visual_config, 0);
    let area = Rect::new(0, 0, 14, 24);
    let mut buffer = Buffer::empty(area);
    widget.render(area, &mut buffer);
    let painted_rows = derived_positions
        .iter()
        .map(|y| {
            (0..14)
                .map(|x| buffer[(x, *y as u16)].symbol())
                .collect::<String>()
        })
        .collect::<Vec<_>>();
    assert!(
        painted_rows.iter().any(|line| line.contains("Duration:"))
            && painted_rows.iter().any(|line| line.contains("30m")),
        "{painted_rows:?}"
    );
    let expected_indent = parent_positions
        .iter()
        .find(|(_, row)| row.kind == crate::ui::renderer::VisualRowKind::DerivedDuration)
        .expect("derived duration row")
        .1
        .depth
        * visual_config.indent_width
        + 2;
    assert!(
        painted_rows.iter().all(|line| {
            line.chars().take_while(|cell| *cell == ' ').count() == expected_indent
                && line
                    .chars()
                    .nth(expected_indent)
                    .is_some_and(|cell| cell != ' ')
        }),
        "{painted_rows:?}"
    );
    assert_eq!(doc.get_block(&parent).unwrap().revision, 0);
}

#[test]
fn time_tracking_cache_reuses_large_source_set_and_running_value_re_evaluates() {
    let mut doc = Document::new();
    let page_key = PageKey::from_name("Time");
    doc.get_or_create_page("Time".to_string());
    let mut ids = Vec::new();
    for index in 0..512 {
        let text = if index == 0 {
            "DOING Work\ntime:: 2026-10-26T09:30:00+00:00".to_string()
        } else {
            format!("Note {index}\ntime:: 2026-10-26T09:00:00+00:00 / 2026-10-26T09:30:00+00:00")
        };
        let id = doc.create_block_with_text(&text);
        doc.add_root_block_to_page(&page_key, id);
        ids.push(id);
    }
    let visual_config = config();
    let link_index = crate::core::index::LinkIndex::new();
    let mut caches = Caches::new();
    let mode = SELECT;
    let clock = |hour| {
        chrono::DateTime::parse_from_rfc3339(&format!("2026-10-26T{hour:02}:00:00Z"))
            .unwrap()
            .to_utc()
    };
    let first = {
        let mut renderer = ViewportRenderer::new(
            &doc,
            &mode,
            &mut caches.wrap,
            &mut caches.format,
            &mut caches.highlight,
            &mut caches.viewport,
            18,
            &visual_config,
            &link_index,
        );
        renderer.set_clock_for_tests(clock(10));
        renderer.build_page_visual_rows(Some(&page_key)).0
    };
    assert_eq!(caches.format.time_tracking_parse_count(), ids.len());
    assert_eq!(
        caches.format.time_tracking_source_conversion_count(),
        ids.len()
    );
    assert!(caches.format.time_tracking_cache_maintenance_steps() <= ids.len() * 2);
    assert!(
        texts(&content_rows(&first, ids[0]))
            .iter()
            .any(|line| line == "Duration: > 30m")
    );
    let second = {
        let mut renderer = ViewportRenderer::new(
            &doc,
            &mode,
            &mut caches.wrap,
            &mut caches.format,
            &mut caches.highlight,
            &mut caches.viewport,
            18,
            &visual_config,
            &link_index,
        );
        renderer.set_clock_for_tests(clock(11));
        renderer.build_page_visual_rows(Some(&page_key)).0
    };
    assert_eq!(caches.format.time_tracking_parse_count(), ids.len());
    assert_eq!(
        caches.format.time_tracking_source_conversion_count(),
        ids.len()
    );
    assert!(caches.format.time_tracking_cache_maintenance_steps() <= ids.len() * 3);
    assert_eq!(
        content_rows(&second, ids[0])
            .iter()
            .filter(|row| row.kind == crate::ui::renderer::VisualRowKind::DerivedDuration)
            .map(|row| row.text.as_ref())
            .collect::<Vec<_>>()
            .join(" "),
        "Duration: > 1h 30m"
    );

    let stream: Vec<_> = ids
        .iter()
        .map(|id| {
            crate::core::view_mode::StreamBlock::content_block(
                *id,
                page_key.clone(),
                chrono::NaiveDate::from_ymd_opt(2026, 10, 26).unwrap(),
            )
        })
        .collect();
    let (stream_rows, error) = {
        let mut renderer = ViewportRenderer::new(
            &doc,
            &mode,
            &mut caches.wrap,
            &mut caches.format,
            &mut caches.highlight,
            &mut caches.viewport,
            18,
            &visual_config,
            &link_index,
        );
        renderer.set_clock_for_tests(clock(11));
        let (rows, _, error) = renderer.build_stream_visual_rows(&stream);
        (rows, error)
    };
    assert!(!error);
    assert_eq!(caches.format.time_tracking_parse_count(), ids.len());
    assert_eq!(
        caches.format.time_tracking_source_conversion_count(),
        ids.len()
    );
    assert!(caches.format.time_tracking_cache_maintenance_steps() <= ids.len() * 4);
    let stream_duration = stream_rows
        .iter()
        .filter_map(|row| match row {
            StreamVisualRow::Content(content)
                if content.block_id == ids[0]
                    && content.kind == crate::ui::renderer::VisualRowKind::DerivedDuration =>
            {
                Some(content.text.as_ref())
            }
            _ => None,
        })
        .collect::<Vec<_>>()
        .join(" ");
    assert_eq!(stream_duration, "Duration: > 1h 30m");

    doc.get_block_mut(&ids[1]).unwrap().insert_text(0, "x");
    let _ = render_page(&doc, &page_key, &mut caches, &visual_config, 18);
    assert_eq!(caches.format.time_tracking_parse_count(), ids.len() + 1);
    assert_eq!(
        caches.format.time_tracking_source_conversion_count(),
        ids.len() + 1
    );
    caches.format.invalidate_block(ids[1]);
    let _ = render_page(&doc, &page_key, &mut caches, &visual_config, 18);
    assert_eq!(caches.format.time_tracking_parse_count(), ids.len() + 2);
    assert_eq!(
        caches.format.time_tracking_source_conversion_count(),
        ids.len() + 2
    );
}

#[test]
fn narrow_nested_journal_warning_wraps_in_painted_buffer() {
    let mut doc = Document::new();
    let page_key = PageKey::from_name("2026_10_26");
    doc.get_or_create_page(page_key.as_str().to_string());
    let root = doc.create_block_with_text("Root");
    let block = doc.create_block_with_text("Note\ntime:: invalid");
    doc.get_block_mut(&root).unwrap().children.push(block);
    doc.get_block_mut(&block).unwrap().parent = Some(root);
    doc.add_root_block_to_page(&page_key, root);
    let visual_config = config();
    let link_index = crate::core::index::LinkIndex::new();
    let mut caches = Caches::new();
    let rows = {
        let mut renderer = ViewportRenderer::new(
            &doc,
            &SELECT,
            &mut caches.wrap,
            &mut caches.format,
            &mut caches.highlight,
            &mut caches.viewport,
            15,
            &visual_config,
            &link_index,
        );
        renderer.set_locale_for_tests("de");
        let blocks = [crate::core::view_mode::StreamBlock::content_block(
            block,
            page_key,
            chrono::NaiveDate::from_ymd_opt(2026, 10, 26).unwrap(),
        )];
        let (rows, _, error) = renderer.build_stream_visual_rows(&blocks);
        assert!(!error);
        rows
    };
    let positions: Vec<_> = rows
        .iter()
        .enumerate()
        .filter_map(|(index, row)| match row {
            StreamVisualRow::Content(content)
                if content.block_id == block
                    && content.kind == crate::ui::renderer::VisualRowKind::DerivedDuration =>
            {
                Some(index)
            }
            _ => None,
        })
        .collect();
    assert!(
        positions.len() > 1,
        "warning was not wrapped: {positions:?}"
    );
    let widget = StreamViewportWidget::new(rows.clone(), None, false, &visual_config, 0);
    let area = Rect::new(0, 0, 15, 20);
    let mut buffer = Buffer::empty(area);
    widget.render(area, &mut buffer);
    let painted_rows = positions
        .iter()
        .map(|y| {
            (0..15)
                .map(|x| buffer[(x, *y as u16)].symbol())
                .collect::<String>()
        })
        .collect::<Vec<_>>();
    assert!(
        painted_rows.iter().any(|line| line.contains("Zeitangaben"))
            && painted_rows.iter().any(|line| line.contains("prüfen")),
        "{painted_rows:?}"
    );
    let derived_depth = rows
        .iter()
        .find_map(|row| match row {
            StreamVisualRow::Content(content)
                if content.block_id == block
                    && content.kind == crate::ui::renderer::VisualRowKind::DerivedDuration =>
            {
                Some(content.depth)
            }
            _ => None,
        })
        .expect("derived warning row");
    let expected_indent = derived_depth * visual_config.indent_width + 2;
    assert!(
        painted_rows.iter().all(|line| {
            line.chars().take_while(|cell| *cell == ' ').count() == expected_indent
                && line
                    .chars()
                    .nth(expected_indent)
                    .is_some_and(|cell| cell != ' ')
        }),
        "{painted_rows:?}"
    );
}

#[test]
fn ten_cell_depth_four_keeps_full_indent_with_no_derived_text_room() {
    let mut doc = Document::new();
    let page_key = PageKey::from_name("2026_10_26");
    doc.get_or_create_page(page_key.as_str().to_string());
    let root = doc.create_block_with_text("Root");
    let level_one = doc.create_block_with_text("Level one");
    let level_two = doc.create_block_with_text("Level two");
    let level_three = doc.create_block_with_text("Level three");
    let duration = doc.create_block_with_text(
        "DONE Timed\ntime:: 2026-10-26T09:00:00+00:00 / 2026-10-26T09:30:00+00:00",
    );
    let warning = doc.create_block_with_text("Note\ntime:: invalid");
    for (parent, child) in [
        (root, level_one),
        (level_one, level_two),
        (level_two, level_three),
        (level_three, duration),
        (level_three, warning),
    ] {
        doc.get_block_mut(&parent).unwrap().children.push(child);
        doc.get_block_mut(&child).unwrap().parent = Some(parent);
    }
    doc.add_root_block_to_page(&page_key, root);

    let visual_config = config();
    assert_eq!(visual_config.indent_width, 2);
    let mut caches = Caches::new();
    let page_rows = render_page(&doc, &page_key, &mut caches, &visual_config, 10);
    let page_widget = PageViewportWidget::new(page_rows.clone(), None, false, &visual_config, 0);
    let area = Rect::new(0, 0, 10, 50);
    let mut page_buffer = Buffer::empty(area);
    let page_derived: Vec<_> = page_rows
        .iter()
        .enumerate()
        .filter_map(|(y, row)| match row {
            PageVisualRow::Content(content)
                if [duration, warning].contains(&content.block_id)
                    && content.kind == crate::ui::renderer::VisualRowKind::DerivedDuration =>
            {
                Some((y, content.block_id, content.depth, content.text.as_ref()))
            }
            _ => None,
        })
        .collect();
    for (y, _, _, _) in &page_derived {
        for x in 0..10 {
            page_buffer[(x, *y as u16)].set_symbol("#");
        }
    }
    page_widget.render(area, &mut page_buffer);

    for block_id in [duration, warning] {
        let owned_rows: Vec<_> = page_derived
            .iter()
            .filter(|(_, owner, _, _)| *owner == block_id)
            .collect();
        assert!(!owned_rows.is_empty(), "page derived row retains its owner");
        assert!(
            owned_rows
                .iter()
                .all(|(_, _, depth, text)| { *depth == 4 && !text.is_empty() })
        );
        let logical_text = owned_rows
            .iter()
            .map(|(_, _, _, text)| *text)
            .collect::<String>();
        let expected = if block_id == duration {
            "Duration:30m"
        } else {
            "Checktimeentries"
        };
        assert_eq!(logical_text, expected);
        for (y, _, _, _) in owned_rows {
            let painted = (0..10)
                .map(|x| page_buffer[(x, *y as u16)].symbol())
                .collect::<String>();
            assert_eq!(painted, "          ", "page row {block_id:?}: {painted:?}");
        }
    }

    let stream_blocks = [duration, warning].map(|block_id| {
        crate::core::view_mode::StreamBlock::content_block(
            block_id,
            page_key.clone(),
            chrono::NaiveDate::from_ymd_opt(2026, 10, 26).unwrap(),
        )
    });
    let link_index = crate::core::index::LinkIndex::new();
    let stream_rows = {
        let mut renderer = ViewportRenderer::new(
            &doc,
            &SELECT,
            &mut caches.wrap,
            &mut caches.format,
            &mut caches.highlight,
            &mut caches.viewport,
            10,
            &visual_config,
            &link_index,
        );
        renderer.set_locale_for_tests("en");
        let (rows, _, error) = renderer.build_stream_visual_rows(&stream_blocks);
        assert!(!error);
        rows
    };
    let stream_widget =
        StreamViewportWidget::new(stream_rows.clone(), None, false, &visual_config, 0);
    let mut stream_buffer = Buffer::empty(area);
    let stream_derived: Vec<_> = stream_rows
        .iter()
        .enumerate()
        .filter_map(|(y, row)| match row {
            StreamVisualRow::Content(content)
                if [duration, warning].contains(&content.block_id)
                    && content.kind == crate::ui::renderer::VisualRowKind::DerivedDuration =>
            {
                Some((y, content.block_id, content.depth, content.text.as_ref()))
            }
            _ => None,
        })
        .collect();
    for (y, _, _, _) in &stream_derived {
        for x in 0..10 {
            stream_buffer[(x, *y as u16)].set_symbol("#");
        }
    }
    stream_widget.render(area, &mut stream_buffer);
    for block_id in [duration, warning] {
        let owned_rows: Vec<_> = stream_derived
            .iter()
            .filter(|(_, owner, _, _)| *owner == block_id)
            .collect();
        assert!(
            !owned_rows.is_empty(),
            "journal derived row retains its owner"
        );
        assert!(
            owned_rows
                .iter()
                .all(|(_, _, depth, text)| { *depth == 4 && !text.is_empty() })
        );
        let logical_text = owned_rows
            .iter()
            .map(|(_, _, _, text)| *text)
            .collect::<String>();
        let expected = if block_id == duration {
            "Duration:30m"
        } else {
            "Checktimeentries"
        };
        assert_eq!(logical_text, expected);
        for (y, _, _, _) in owned_rows {
            let painted = (0..10)
                .map(|x| stream_buffer[(x, *y as u16)].symbol())
                .collect::<String>();
            assert_eq!(
                painted, "          ",
                "journal row {block_id:?}: {painted:?}"
            );
        }
    }

    assert_eq!(
        doc.get_block(&duration).unwrap().text.to_string(),
        "DONE Timed\ntime:: 2026-10-26T09:00:00+00:00 / 2026-10-26T09:30:00+00:00"
    );
    assert_eq!(
        doc.get_block(&warning).unwrap().text.to_string(),
        "Note\ntime:: invalid"
    );
    assert_eq!(doc.get_block(&duration).unwrap().revision, 0);
    assert_eq!(doc.get_block(&warning).unwrap().revision, 0);
}

#[test]
fn cockpit_task_text_keeps_invalid_duplicate_malformed_and_unrelated_lines() {
    let fixture = fixture();
    let rows = render_cockpit(&fixture.doc, &mut Caches::new(), &config());

    assert_eq!(
        texts(&content_rows(&rows, fixture.problem)),
        vec![
            "Fix it",
            "due:: 2026-02-30",
            "priority:: low",
            "PRIORITY:: low",
            "owner:: Ana",
        ]
    );
    assert_eq!(
        texts(&content_rows(&rows, fixture.malformed)),
        vec!["Call", "due::2026-10-27", "priority::high"]
    );
}

#[test]
fn cockpit_task_text_hides_mixed_case_keys_and_keeps_fenced_candidates() {
    let mut doc = Document::new();
    let page_key = PageKey::from_name("Work");
    doc.get_or_create_page("Work".to_string());
    let mixed = doc.create_block_with_text("TODO Mixed\nDUE:: [[2026-10-27]]\nPriority:: low");
    let fenced =
        doc.create_block_with_text("TODO Fenced\n```\ndue:: 2026-10-27\npriority:: high\n```");
    doc.add_root_block_to_page(&page_key, mixed);
    doc.add_root_block_to_page(&page_key, fenced);

    let rows = render_cockpit(&doc, &mut Caches::new(), &config());

    assert_eq!(texts(&content_rows(&rows, mixed)), vec!["Mixed"]);
    let fenced_text = texts(&content_rows(&rows, fenced)).join("\n");
    assert!(fenced_text.starts_with("Fenced"), "{fenced_text:?}");
    assert!(fenced_text.contains("due:: 2026-10-27"), "{fenced_text:?}");
    assert!(fenced_text.contains("priority:: high"), "{fenced_text:?}");
}

#[test]
fn cockpit_rechecks_time_line_hiding_when_injected_clock_makes_future_start_valid() {
    let mut doc = Document::new();
    let page_key = PageKey::from_name("Work");
    doc.get_or_create_page("Work".to_string());
    let task = doc.create_block_with_text("DOING Future\ntime:: 2026-10-26T10:30:00+00:00");
    doc.add_root_block_to_page(&page_key, task);
    let at = |hour| {
        chrono::DateTime::parse_from_rfc3339(&format!("2026-10-26T{hour:02}:00:00Z"))
            .unwrap()
            .to_utc()
    };
    let mut caches = Caches::new();
    let before = render_cockpit_at(&doc, &mut caches, &config(), at(10));
    assert!(
        texts(&content_rows(&before, task))
            .iter()
            .any(|row| row.contains("time::"))
    );
    let after = render_cockpit_at(&doc, &mut caches, &config(), at(11));
    assert!(
        !texts(&content_rows(&after, task))
            .iter()
            .any(|row| row.contains("time::"))
    );
    assert_eq!(
        doc.get_block(&task).unwrap().text.to_string(),
        "DOING Future\ntime:: 2026-10-26T10:30:00+00:00"
    );
}

#[test]
fn cockpit_and_source_page_render_the_same_block_independently_with_shared_caches() {
    let mut fixture = fixture();
    let code = fixture.doc.create_block_with_text(CODE_TASK);
    fixture.doc.add_root_block_to_page(&fixture.page_key, code);
    let config = config();
    // Render the page at the cockpit's Task width, so wrap and highlight
    // cache keys (block, width, revision, render mode) coincide.
    let width = cockpit_task_width(&fixture.doc, &config);
    assert!(width < COCKPIT_WIDTH);
    let page_key = fixture.page_key.clone();
    let page =
        |doc: &Document, caches: &mut Caches| render_page(doc, &page_key, caches, &config, width);

    let fresh_page = page(&fixture.doc, &mut Caches::new());
    let fresh_cockpit = render_cockpit(&fixture.doc, &mut Caches::new(), &config);
    assert_eq!(
        texts(&content_rows(&fresh_page, fixture.valid)),
        vec![
            "TODO Review plan",
            "note:: keep",
            "due:: 2026-10-27",
            "priority:: high",
        ]
    );
    assert_eq!(
        texts(&content_rows(&fresh_cockpit, fixture.valid)),
        vec!["Review plan", "note:: keep"]
    );
    let page_code = texts(&content_rows(&fresh_page, code)).join("\n");
    let cockpit_code = content_rows(&fresh_cockpit, code);
    assert!(page_code.contains("due:: 2026-10-27"), "{page_code:?}");
    assert!(
        !texts(&cockpit_code).join("\n").contains("due::"),
        "{cockpit_code:?}"
    );
    assert!(
        cockpit_code
            .iter()
            .any(|row| row.text.contains("alpha") && !row.spans.is_empty()),
        "code rows are syntax highlighted: {cockpit_code:?}"
    );

    let blocks = [fixture.valid, fixture.problem, code];
    let assert_same = |rows: &[PageVisualRow], fresh: &[PageVisualRow], what: &str| {
        for block in blocks {
            assert_eq!(snapshot(rows, block), snapshot(fresh, block), "{what}");
        }
    };

    // Page first, then cockpit, then page again: neither serves the other.
    let mut caches = Caches::new();
    assert_same(&page(&fixture.doc, &mut caches), &fresh_page, "page");
    let cockpit = render_cockpit(&fixture.doc, &mut caches, &config);
    assert_same(&cockpit, &fresh_cockpit, "cockpit after page");
    assert_same(&page(&fixture.doc, &mut caches), &fresh_page, "page again");

    // Cockpit first, then page, then cockpit again.
    let mut caches = Caches::new();
    let cockpit = render_cockpit(&fixture.doc, &mut caches, &config);
    assert_same(&cockpit, &fresh_cockpit, "cockpit");
    assert_same(
        &page(&fixture.doc, &mut caches),
        &fresh_page,
        "page after cockpit",
    );
    let cockpit = render_cockpit(&fixture.doc, &mut caches, &config);
    assert_same(&cockpit, &fresh_cockpit, "cockpit again");

    // An edit bumps the revision; both presentations follow the new text.
    let block = fixture.doc.get_block_mut(&fixture.valid).unwrap();
    block.insert_text("TODO Review **plan**".len(), " now");
    let cockpit = render_cockpit(&fixture.doc, &mut caches, &config);
    assert_eq!(
        texts(&content_rows(&cockpit, fixture.valid)),
        vec!["Review plan now", "note:: keep"]
    );
    let rows = page(&fixture.doc, &mut caches);
    assert_eq!(
        texts(&content_rows(&rows, fixture.valid))[0],
        "TODO Review plan now"
    );

    // Invalidation (Undo/Redo, reload) drops every variant of the block.
    caches.wrap.invalidate_block(fixture.valid);
    caches.format.invalidate_block(fixture.valid);
    caches.highlight.invalidate_block(code);
    let rows = page(&fixture.doc, &mut caches);
    assert_eq!(
        texts(&content_rows(&rows, fixture.valid))[0],
        "TODO Review plan now"
    );
    assert_eq!(snapshot(&rows, code), snapshot(&fresh_page, code));
    let cockpit = render_cockpit(&fixture.doc, &mut caches, &config);
    assert_eq!(
        texts(&content_rows(&cockpit, fixture.valid))[0],
        "Review plan now"
    );
    assert_eq!(snapshot(&cockpit, code), snapshot(&fresh_cockpit, code));
}
