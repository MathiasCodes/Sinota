// Task cockpit narrow viewport fallback (spec/180-task-cockpit.md §3.4,
// TC-24).
//
// With the test configuration (indentation 2, Status 6, Due 10 and Source 6
// cells) the table keeps its Source column down to a width of 49 cells and
// drops it down to 42 cells; narrower viewports use the compact layout.

use super::task_cockpit_table_tests::{
    Cockpit, build, cells, config, first_row_index, markers, paint, row_indices,
};
use super::*;
use crate::core::view_mode::{
    TasksOverviewGrouping, TasksOverviewOptions, collect_tasks_overview_projection,
};
use crate::ui::test_utils::get_buffer_line;

const WITH_SOURCE_MIN: usize = 54;
const WITHOUT_SOURCE_MIN: usize = 47;
const DUE_WIDTH: usize = 10;

fn label(key: &str) -> String {
    rust_i18n::t!(key).to_string()
}

fn column_header(cockpit: &Cockpit) -> Option<&str> {
    cockpit
        .rows
        .iter()
        .find(|row| {
            matches!(row, PageVisualRow::BacklinksHeader { text, .. }
                if text.contains(&label("tasks_overview.column.status")))
        })
        .map(PageVisualRow::text)
}

fn table(cockpit: &Cockpit) -> CockpitTableLayout {
    match cockpit.layout {
        CockpitLayout::Table(table) => table,
        CockpitLayout::Compact => panic!("table layout expected at this width"),
    }
}

/// Trimmed texts of the non-selectable detail rows that follow `block`'s
/// task text rows.
fn details_after(cockpit: &Cockpit, block: BlockId) -> Vec<String> {
    let last = *row_indices(&cockpit.rows, block).last().expect("task rows");
    cockpit.rows[last + 1..]
        .iter()
        .take_while(|row| {
            matches!(
                row,
                PageVisualRow::BacklinksHeader {
                    is_section_header: false,
                    ..
                } | PageVisualRow::StyledBacklinksHeader {
                    is_section_header: false,
                    ..
                }
            )
        })
        .map(|row| row.text().trim().to_string())
        .collect()
}

fn without_spaces(text: &str) -> String {
    text.split_whitespace().collect()
}

/// Text of every row painted at `width`, with trailing blanks removed.
fn painted_lines(cockpit: &Cockpit, config: &VisualConfig, width: usize) -> Vec<String> {
    let buffer = paint(&cockpit.rows, config, None, width as u16, width as u16);
    (0..cockpit.rows.len())
        .map(|y| get_buffer_line(&buffer, y as u16).trim_end().to_string())
        .collect()
}

/// Asserts that every row's text is painted completely within `width`.
fn assert_nothing_clipped(cockpit: &Cockpit, config: &VisualConfig, width: usize) {
    let lines = painted_lines(cockpit, config, width);
    for (row, line) in cockpit.rows.iter().zip(&lines) {
        let text = row.text().trim();
        if matches!(row, PageVisualRow::PageHeader { .. }) || text.is_empty() {
            continue;
        }
        assert!(
            UnicodeWidthStr::width(text) <= width,
            "row wider than {width}: {text:?}"
        );
        assert!(
            line.contains(text),
            "clipped at {width}: {text:?} in {line:?}"
        );
    }
}

#[test]
fn source_column_is_kept_while_the_task_column_has_twenty_cells() {
    let fixture = markers();
    let config = config();
    let cockpit = build(
        &fixture.doc,
        &config,
        TasksOverviewGrouping::Date,
        None,
        WITH_SOURCE_MIN,
    );
    let layout = table(&cockpit);
    assert_eq!(layout.task_width, 20);
    assert_eq!(layout.source_width, Some(6));
    let header = column_header(&cockpit).expect("column header");
    assert!(header.contains(&label("tasks_overview.column.source")));

    let buffer = paint(
        &cockpit.rows,
        &config,
        None,
        WITH_SOURCE_MIN as u16,
        WITH_SOURCE_MIN as u16,
    );
    let y = first_row_index(&cockpit.rows, fixture.high);
    assert_eq!(cells(&buffer, y, cockpit.source_x(), 4), "Work");
    assert_nothing_clipped(&cockpit, &config, WITH_SOURCE_MIN);
}

#[test]
fn source_column_and_label_are_dropped_below_twenty_task_cells() {
    let fixture = markers();
    let config = config();
    for width in [WITH_SOURCE_MIN - 1, WITHOUT_SOURCE_MIN] {
        for grouping in [
            TasksOverviewGrouping::Date,
            TasksOverviewGrouping::SourcePage,
        ] {
            let cockpit = build(&fixture.doc, &config, grouping, None, width);
            let layout = table(&cockpit);
            assert_eq!(layout.source_width, None);
            assert!(layout.task_width >= 20, "width {width}");
            assert_eq!(
                cockpit.source_x() - 1,
                width,
                "Time is the last column when Source is omitted"
            );

            let header = column_header(&cockpit).expect("column header");
            assert!(!header.contains(&label("tasks_overview.column.source")));
            assert!(header.contains(&label("tasks_overview.column.due")));

            let buffer = paint(&cockpit.rows, &config, None, width as u16, width as u16);
            let y = first_row_index(&cockpit.rows, fixture.high);
            assert_eq!(cells(&buffer, y, cockpit.priority_x(), 1), "↑");
            assert_eq!(cells(&buffer, y, cockpit.due_x(), DUE_WIDTH), "2026-10-27");
            let y = first_row_index(&cockpit.rows, fixture.bad_due);
            assert_eq!(cells(&buffer, y, cockpit.due_x(), 1), "!");
            for row in &cockpit.rows {
                if let PageVisualRow::Content(content) = row {
                    let columns = content.task_table.as_deref().expect("table row");
                    assert_eq!(columns.trailing.len(), 2, "Due and Time cells follow Task");
                }
            }
            assert_nothing_clipped(&cockpit, &config, width);
        }
    }
}

#[test]
fn compact_layout_is_used_when_even_without_source_task_is_too_narrow() {
    let fixture = markers();
    let config = config();
    let width = WITHOUT_SOURCE_MIN - 1;
    let cockpit = build(
        &fixture.doc,
        &config,
        TasksOverviewGrouping::Date,
        None,
        width,
    );
    assert_eq!(cockpit.layout, CockpitLayout::Compact);
    assert_eq!(column_header(&cockpit), None, "no column header");

    // Task text keeps its status keyword; valid property lines stay hidden.
    let texts = |block| {
        row_indices(&cockpit.rows, block)
            .into_iter()
            .map(|index| cockpit.rows[index].text().to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(texts(fixture.high), ["TODO High task"]);
    assert_eq!(texts(fixture.normal), ["DOING Normal task"]);
    assert_eq!(texts(fixture.done), ["DONE Done task"]);
    assert_eq!(
        texts(fixture.bad_priority),
        ["TODO Bad priority", "priority:: urgent"]
    );
    for row in &cockpit.rows {
        if let PageVisualRow::Content(content) = row {
            assert!(content.task_table.is_none(), "no table cells");
            assert_eq!(content.depth, 1, "one level inside the group");
        }
    }

    // A wrapped, non-selectable detail line follows the task text: due date,
    // priority and source, then any warning.
    let high = details_after(&cockpit, fixture.high);
    assert!(high.len() >= 2, "detail line wraps at {width}: {high:?}");
    assert_eq!(
        without_spaces(&high.concat()),
        without_spaces(&format!(
            "{} · {} · {}",
            rust_i18n::t!("tasks_overview.due", date = "2026-10-27"),
            rust_i18n::t!(
                "tasks_overview.priority",
                priority = label("tasks_overview.priority_high")
            ),
            rust_i18n::t!("tasks_overview.source", page = "Work"),
        )),
        "{high:?}"
    );
    let warning = label("tasks_overview.warning");
    assert!(!high.contains(&warning));
    for block in [fixture.bad_priority, fixture.bad_due] {
        let details = details_after(&cockpit, block);
        assert_eq!(details.last(), Some(&warning), "{details:?}");
    }
    assert_nothing_clipped(&cockpit, &config, width);
}

#[test]
fn compact_layout_paints_task_text_markers_and_warnings_unclipped_at_minimum_widths() {
    let fixture = markers();
    let config = config();
    for width in 10..WITHOUT_SOURCE_MIN {
        let cockpit = build(
            &fixture.doc,
            &config,
            TasksOverviewGrouping::SourcePage,
            Some(fixture.low),
            width,
        );
        assert_eq!(cockpit.layout, CockpitLayout::Compact);
        assert_nothing_clipped(&cockpit, &config, width);
        let joined: String = row_indices(&cockpit.rows, fixture.bad_due)
            .into_iter()
            .map(|index| cockpit.rows[index].text().to_string())
            .collect();
        assert_eq!(
            joined.split_whitespace().collect::<String>(),
            "DOINGBaddue due::2026-02-30"
                .split_whitespace()
                .collect::<String>(),
            "width {width}"
        );
        let details = without_spaces(&details_after(&cockpit, fixture.bad_due).concat());
        assert_eq!(
            details,
            // A missing priority is effective normal priority (spec 180 §2).
            without_spaces(&format!(
                "{} · {}{}",
                rust_i18n::t!(
                    "tasks_overview.priority",
                    priority = label("tasks_overview.priority_normal")
                ),
                rust_i18n::t!("tasks_overview.source", page = "Home"),
                label("tasks_overview.warning")
            )),
            "width {width}"
        );
        assert_eq!(
            cockpit.cursor.map(|(row, _)| row),
            Some(first_row_index(&cockpit.rows, fixture.low)),
            "selection stays on the selected task"
        );
    }
}

#[test]
fn compact_running_and_paused_time_values_use_only_their_configured_colours() {
    let mut doc = Document::new();
    let source_name = "Cafe\u{301} Notes";
    let page = PageKey::from_name(source_name);
    doc.get_or_create_page(source_name.to_string());
    let running = doc.create_block_with_text(
        "DOING Running\ndue:: 2026-10-27\npriority:: high\ntime:: 2026-10-26T09:00:00+00:00",
    );
    let paused = doc.create_block_with_text(
        "DOING Paused\ndue:: 2026-10-27\npriority:: high\ntime:: 2026-10-26T08:00:00+00:00 / 2026-10-26T09:00:00+00:00",
    );
    doc.add_root_block_to_page(&page, running);
    doc.add_root_block_to_page(&page, paused);
    let mut visual = config();
    visual.time_tracking.running_color = ratatui::style::Color::Magenta;
    visual.time_tracking.paused_color = ratatui::style::Color::Cyan;
    let source_detail = rust_i18n::t!("tasks_overview.source", page = source_name).to_string();
    let mut detail_row_counts = Vec::new();
    for width in [28, 40] {
        let mut wrap = WrapCache::new();
        let mut format = FormatCache::new();
        let mut highlight = SyntaxHighlightCache::new();
        let mut viewport = Viewport::default();
        let link_index = crate::core::index::LinkIndex::new();
        let mode = EditorMode::Select {
            selected_block: Some(running),
            multi_block_selection: None,
            table_row_selection: None,
        };
        let mut renderer = ViewportRenderer::new(
            &doc,
            &mode,
            &mut wrap,
            &mut format,
            &mut highlight,
            &mut viewport,
            width,
            &visual,
            &link_index,
        );
        renderer.set_clock_for_tests(
            chrono::DateTime::parse_from_rfc3339("2026-10-26T10:00:00Z")
                .unwrap()
                .to_utc(),
        );
        let projection = collect_tasks_overview_projection(
            &doc,
            TasksOverviewOptions {
                grouping: TasksOverviewGrouping::SourcePage,
                show_completed: true,
                reference_date: chrono::NaiveDate::from_ymd_opt(2026, 10, 26),
            },
        );
        assert_eq!(renderer.cockpit_layout(&projection), CockpitLayout::Compact);
        let (rows, _, had_error) = renderer.build_tasks_overview_visual_rows("Tasks", &projection);
        assert!(!had_error);
        let mut buffer = Buffer::empty(Rect::new(0, 0, width as u16, rows.len() as u16));
        Widget::render(
            PageViewportWidget::new(rows.clone(), None, false, &visual, 0),
            Rect::new(0, 0, width as u16, rows.len() as u16),
            &mut buffer,
        );

        if width == 40 {
            let (source_row, source_x) = rows
                .iter()
                .enumerate()
                .find_map(|(index, row)| {
                    let PageVisualRow::StyledBacklinksHeader { text, .. } = row else {
                        return None;
                    };
                    text.find(source_name)
                        .map(|at| (index, unicode_width::UnicodeWidthStr::width(&text[..at])))
                })
                .expect("source label remains together on the wider wrapped detail line");
            let row = &rows[source_row];
            assert!(matches!(row, PageVisualRow::StyledBacklinksHeader { .. }));
            assert_eq!(row.block_id(), None);
            assert_eq!(
                page_visual_row_to_document_position(row, source_x as u16, &visual),
                None,
                "compact detail rows do not map to source content"
            );
            let accent_x = source_x + unicode_width::UnicodeWidthStr::width("Caf");
            assert_eq!(
                buffer[(accent_x as u16, source_row as u16)].symbol(),
                "e\u{301}"
            );
            let next_letter_x = source_x + unicode_width::UnicodeWidthStr::width("Cafe\u{301} ");
            assert_eq!(
                buffer[(next_letter_x as u16, source_row as u16)].symbol(),
                "N"
            );
        }

        let styled_value = |colour| {
            rows.iter()
                .enumerate()
                .find_map(|(index, row)| match row {
                    PageVisualRow::StyledBacklinksHeader { text, spans, .. } => spans
                        .iter()
                        .find(|span| span.style.fg == Some(colour))
                        .map(|span| (index, text[..span.start].chars().count())),
                    _ => None,
                })
                .expect("painted time value segment")
        };
        let (running_y, running_x) = styled_value(ratatui::style::Color::Magenta);
        let (paused_y, paused_x) = styled_value(ratatui::style::Color::Cyan);
        assert_eq!(
            buffer[(running_x as u16, running_y as u16)].fg,
            ratatui::style::Color::Magenta
        );
        assert_eq!(
            buffer[(paused_x as u16, paused_y as u16)].fg,
            ratatui::style::Color::Cyan
        );
        let marker = |needle: &str| {
            rows.iter()
                .enumerate()
                .find_map(|(index, row)| match row {
                    PageVisualRow::StyledBacklinksHeader { text, .. } => text
                        .find(needle)
                        .map(|at| (index, text[..at].chars().count())),
                    _ => None,
                })
                .expect("painted time marker")
        };
        for (needle, expected) in [(">", ">"), ("||", "|")] {
            let (y, x) = marker(needle);
            assert_eq!(buffer[(x as u16, y as u16)].symbol(), expected);
            assert_eq!(
                buffer[(x as u16, y as u16)].fg,
                ratatui::style::Color::DarkGray
            );
        }
        let running_rows = row_indices(&rows, running);
        assert!(
            running_rows
                .iter()
                .any(|&row| rows[row].text().contains("Running"))
        );
        let details = rows[running_rows.last().copied().unwrap() + 1..]
            .iter()
            .take_while(|row| matches!(row, PageVisualRow::StyledBacklinksHeader { .. }))
            .map(|row| row.text().trim_start().to_string())
            .collect::<String>();
        assert!(
            without_spaces(&details).contains(&without_spaces(&format!(
                "Due: 2026-10-27 · Priority: High · > 1h · {source_detail}"
            ))),
            "width {width}: {details:?}"
        );
        let paused_rows = row_indices(&rows, paused);
        assert!(
            paused_rows
                .iter()
                .any(|&row| rows[row].text().contains("Paused"))
        );
        let paused_details = rows[paused_rows.last().copied().unwrap() + 1..]
            .iter()
            .take_while(|row| matches!(row, PageVisualRow::StyledBacklinksHeader { .. }))
            .map(|row| row.text().trim_start().to_string())
            .collect::<String>();
        assert!(
            without_spaces(&paused_details).contains(&without_spaces(&format!(
                "Due: 2026-10-27 · Priority: High · || 1h · {source_detail}"
            ))),
            "width {width}: {paused_details:?}"
        );
        detail_row_counts.push(
            rows[running_rows.last().copied().unwrap() + 1..]
                .iter()
                .take_while(|row| matches!(row, PageVisualRow::StyledBacklinksHeader { .. }))
                .count(),
        );
        for (y, row) in rows.iter().enumerate() {
            if matches!(row, PageVisualRow::StyledBacklinksHeader { .. }) {
                assert_eq!(
                    buffer[(0, y as u16)].fg,
                    ratatui::style::Color::DarkGray,
                    "unstyled detail text stays muted: {:?}",
                    row.text()
                );
            }
        }
    }
    assert!(
        detail_row_counts[0] > detail_row_counts[1],
        "narrow details wrap further"
    );
}

#[test]
fn compact_time_and_repair_warnings_wrap_in_real_buffers_for_both_locales() {
    let mut doc = Document::new();
    let work = PageKey::from_name("Work");
    let other = PageKey::from_name("Other");
    doc.get_or_create_page("Work".to_string());
    doc.get_or_create_page("Other".to_string());
    let long = doc.create_block_with_text(
        "DONE Long duration\ntime:: 1900-01-01T00:00:00+00:00 / 2020-01-01T00:00:00+00:00",
    );
    let invalid = doc.create_block_with_text(
        "TODO Repair task\ndue:: invalid\npriority:: urgent\ntime:: broken",
    );
    doc.add_root_block_to_page(&work, long);
    doc.add_root_block_to_page(&other, invalid);
    let width = 28;
    for locale in ["en", "de"] {
        let config = config();
        let mut wrap = WrapCache::new();
        let mut format = FormatCache::new();
        let mut highlight = SyntaxHighlightCache::new();
        let mut viewport = Viewport::default();
        let link_index = crate::core::index::LinkIndex::new();
        let mode = EditorMode::Select {
            selected_block: Some(invalid),
            multi_block_selection: None,
            table_row_selection: None,
        };
        let mut renderer = ViewportRenderer::new(
            &doc,
            &mode,
            &mut wrap,
            &mut format,
            &mut highlight,
            &mut viewport,
            width,
            &config,
            &link_index,
        );
        renderer.set_locale_for_tests(locale);
        renderer.set_clock_for_tests(
            chrono::DateTime::parse_from_rfc3339("2026-10-26T10:00:00Z")
                .unwrap()
                .to_utc(),
        );
        let projection = collect_tasks_overview_projection(
            &doc,
            TasksOverviewOptions {
                grouping: TasksOverviewGrouping::SourcePage,
                show_completed: true,
                reference_date: chrono::NaiveDate::from_ymd_opt(2026, 10, 26),
            },
        );
        assert_eq!(renderer.cockpit_layout(&projection), CockpitLayout::Compact);
        let (rows, cursor, had_error) =
            renderer.build_tasks_overview_visual_rows("Tasks", &projection);
        assert!(!had_error);
        assert_eq!(
            cursor.map(|(row, _)| rows[row].block_id()),
            Some(Some(invalid))
        );
        let mut buffer = Buffer::empty(Rect::new(0, 0, width as u16, rows.len() as u16));
        Widget::render(
            PageViewportWidget::new(rows.clone(), None, false, &config, 0),
            Rect::new(0, 0, width as u16, rows.len() as u16),
            &mut buffer,
        );
        let mut painted = String::new();
        for y in 0..rows.len() {
            for x in 0..width {
                painted.push_str(buffer[(x as u16, y as u16)].symbol());
            }
        }
        let compacted = painted.split_whitespace().collect::<String>();
        assert!(compacted.contains("1051896h"), "{locale}: {painted:?}");
        assert!(
            compacted.contains("due::invalid")
                && compacted.contains("priority::urgent")
                && compacted.contains("time::broken"),
            "{locale}: {painted:?}"
        );
        assert!(
            compacted.contains(if locale == "en" {
                "Checktimeentries"
            } else {
                "Zeitangabenprüfen"
            }),
            "{locale}: {painted:?}"
        );
        assert!(
            rows.iter().any(
                |row| matches!(row, PageVisualRow::Content(content) if content.block_id == long)
            )
        );
        assert!(rows.iter().any(
            |row| matches!(row, PageVisualRow::Content(content) if content.block_id == invalid)
        ));
    }
}

#[test]
fn selection_follows_the_selected_task_across_layout_switches() {
    let fixture = markers();
    let config = config();
    for width in [
        80,
        WITH_SOURCE_MIN,
        WITH_SOURCE_MIN - 1,
        WITHOUT_SOURCE_MIN - 1,
        20,
        80,
    ] {
        let cockpit = build(
            &fixture.doc,
            &config,
            TasksOverviewGrouping::Date,
            Some(fixture.bad_due),
            width,
        );
        let first = first_row_index(&cockpit.rows, fixture.bad_due);
        assert_eq!(cockpit.cursor, Some((first, 0)), "width {width}");
        let buffer = paint(
            &cockpit.rows,
            &config,
            Some(fixture.bad_due),
            width as u16,
            width as u16,
        );
        let highlighted =
            |y: usize| (0..width as u16).any(|x| buffer[(x, y as u16)].bg == config.selection_bg);
        for y in row_indices(&cockpit.rows, fixture.bad_due) {
            assert!(highlighted(y), "width {width}, row {y}");
        }
        assert!(!highlighted(first_row_index(&cockpit.rows, fixture.high)));
    }
}

/// Render caches shared between cockpit renderings.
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

/// Layout and task content rows (text and spans) of one cockpit rendering at
/// `width` with `caches`.
fn render_tasks(
    doc: &Document,
    caches: &mut Caches,
    config: &VisualConfig,
    width: usize,
) -> (CockpitLayout, Vec<(String, Vec<VisualSpan>)>) {
    let link_index = crate::core::index::LinkIndex::new();
    let mode = EditorMode::Select {
        selected_block: None,
        multi_block_selection: None,
        table_row_selection: None,
    };
    let projection = collect_tasks_overview_projection(
        doc,
        TasksOverviewOptions {
            grouping: TasksOverviewGrouping::Date,
            show_completed: true,
            reference_date: chrono::NaiveDate::from_ymd_opt(2026, 10, 26),
        },
    );
    let mut renderer = ViewportRenderer::new(
        doc,
        &mode,
        &mut caches.wrap,
        &mut caches.format,
        &mut caches.highlight,
        &mut caches.viewport,
        width,
        config,
        &link_index,
    );
    let layout = renderer.cockpit_layout(&projection);
    let (rows, _, had_error) = renderer.build_tasks_overview_visual_rows("Tasks", &projection);
    assert!(!had_error);
    let rows = rows
        .iter()
        .filter_map(|row| match row {
            PageVisualRow::Content(content) => {
                Some((content.text.to_string(), content.spans.clone()))
            }
            _ => None,
        })
        .collect();
    (layout, rows)
}

#[test]
fn compact_and_table_text_stay_apart_in_shared_caches() {
    // Table at 66 and compact at 41 cells both wrap task text at 37 cells, so
    // only the text variant tells their cache entries apart. The plain task
    // exercises the wrap cache; the fenced code block, whose wrapped entry is
    // keyed by its reduced code width, exercises the syntax-highlight cache.
    const TABLE_WIDTH: usize = 71;
    const COMPACT_WIDTH: usize = 41;
    const TASK_WRAP_WIDTH: usize = 37;
    let mut doc = Document::new();
    let page = PageKey::from_name("Work");
    doc.get_or_create_page("Work".to_string());
    for text in [
        "TODO Plain task
priority:: high",
        "TODO Code task
priority:: high
```rust
let answer = 42;
```",
    ] {
        let task = doc.create_block_with_text(text);
        doc.add_root_block_to_page(&page, task);
    }
    let config = config();

    let fresh = |width| render_tasks(&doc, &mut Caches::new(), &config, width);
    let (table_layout, table) = fresh(TABLE_WIDTH);
    let (compact_layout, compact) = fresh(COMPACT_WIDTH);
    match table_layout {
        CockpitLayout::Table(layout) => {
            assert_eq!(layout.task_width, TASK_WRAP_WIDTH);
            assert!(layout.source_width.is_some());
        }
        CockpitLayout::Compact => panic!("table layout expected at {TABLE_WIDTH}"),
    }
    assert_eq!(compact_layout, CockpitLayout::Compact);
    // Compact task text sits behind the indentation and the "* " bullet.
    assert_eq!(
        COMPACT_WIDTH - config.indent_width - 2,
        TASK_WRAP_WIDTH,
        "same task wrap width"
    );
    let has_row = |rows: &[(String, Vec<VisualSpan>)], text: &str| {
        rows.iter().any(|(row_text, _)| row_text == text)
    };
    assert!(has_row(&table, "Plain task") && has_row(&table, "Code task"));
    assert!(has_row(&compact, "TODO Plain task") && has_row(&compact, "TODO Code task"));
    assert!(
        table
            .iter()
            .any(|(text, _)| text.contains("let answer = 42;")),
        "{table:?}"
    );
    assert!(
        compact
            .iter()
            .any(|(text, _)| text.contains("let answer = 42;")),
        "{compact:?}"
    );

    for order in [[TABLE_WIDTH, COMPACT_WIDTH], [COMPACT_WIDTH, TABLE_WIDTH]] {
        let mut shared = Caches::new();
        for width in order.into_iter().chain(order) {
            let expected = if width == TABLE_WIDTH {
                &table
            } else {
                &compact
            };
            let (_, rows) = render_tasks(&doc, &mut shared, &config, width);
            assert_eq!(&rows, expected, "order {order:?}, width {width}");
        }
    }
}
