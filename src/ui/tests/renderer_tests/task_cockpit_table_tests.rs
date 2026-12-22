// Task cockpit table layout (spec/180-task-cockpit.md §3.4, TC-21).

use super::*;
use crate::core::config::DateHeaderColor;
use crate::core::view_mode::{
    TasksOverviewGrouping, TasksOverviewOptions, collect_tasks_overview_projection,
};
use crate::ui::renderer::{CockpitLayout, CockpitTableLayout};
use crate::ui::test_utils::get_buffer_line;

const WIDTH: usize = 80;
const DUE_WIDTH: usize = 10;
/// Width of the standard bullet `"* "` of [`config`].
const BULLET_WIDTH: usize = 2;

pub(super) fn config() -> VisualConfig {
    let mut config = VisualConfig::test_default();
    config.standard_bullet = "* ".to_string();
    config.collapsed_bullet = ">> ".to_string();
    config.task_status.doing.keyword_color = DateHeaderColor::Named(Color::Magenta);
    config
}

fn options(grouping: TasksOverviewGrouping) -> TasksOverviewOptions {
    TasksOverviewOptions {
        grouping,
        show_completed: true,
        reference_date: chrono::NaiveDate::from_ymd_opt(2026, 10, 26),
    }
}

/// Built rows of one cockpit rendering plus its column layout. The widths are
/// those of the table layout; they are zero in the compact layout, and
/// `source_width` is zero when the Source column is omitted.
pub(super) struct Cockpit {
    pub(super) rows: Vec<PageVisualRow>,
    pub(super) cursor: Option<(usize, usize)>,
    pub(super) layout: CockpitLayout,
    pub(super) status_width: usize,
    pub(super) task_width: usize,
    pub(super) time_width: usize,
    pub(super) source_width: usize,
    pub(super) indent: usize,
}

impl Cockpit {
    pub(super) fn priority_x(&self) -> usize {
        self.indent
    }
    pub(super) fn status_x(&self) -> usize {
        self.priority_x() + 2
    }
    pub(super) fn task_x(&self) -> usize {
        self.status_x() + self.status_width + 1
    }
    /// Start of the task text: after the bullet `"* "` of the test config.
    pub(super) fn text_x(&self) -> usize {
        self.task_x() + BULLET_WIDTH
    }
    pub(super) fn text_width(&self) -> usize {
        self.task_width - BULLET_WIDTH
    }
    pub(super) fn due_x(&self) -> usize {
        self.task_x() + self.task_width + 1
    }
    pub(super) fn time_x(&self) -> usize {
        self.due_x() + DUE_WIDTH + 1
    }
    pub(super) fn source_x(&self) -> usize {
        self.time_x() + self.time_width + 1
    }
}

pub(super) fn build(
    doc: &Document,
    config: &VisualConfig,
    grouping: TasksOverviewGrouping,
    selected_block: Option<BlockId>,
    width: usize,
) -> Cockpit {
    build_with_locale(doc, config, grouping, selected_block, width, None)
}

fn build_with_locale(
    doc: &Document,
    config: &VisualConfig,
    grouping: TasksOverviewGrouping,
    selected_block: Option<BlockId>,
    width: usize,
    locale: Option<&'static str>,
) -> Cockpit {
    build_with_locale_and_clock(doc, config, grouping, selected_block, width, locale, None)
}

fn build_with_clock(
    doc: &Document,
    config: &VisualConfig,
    grouping: TasksOverviewGrouping,
    selected_block: Option<BlockId>,
    width: usize,
    now: chrono::DateTime<chrono::Utc>,
) -> Cockpit {
    build_with_locale_and_clock(
        doc,
        config,
        grouping,
        selected_block,
        width,
        None,
        Some(now),
    )
}

fn build_with_locale_and_clock(
    doc: &Document,
    config: &VisualConfig,
    grouping: TasksOverviewGrouping,
    selected_block: Option<BlockId>,
    width: usize,
    locale: Option<&'static str>,
    now: Option<chrono::DateTime<chrono::Utc>>,
) -> Cockpit {
    let link_index = crate::core::index::LinkIndex::new();
    let mut wrap_cache = WrapCache::new();
    let mut format_cache = FormatCache::new();
    let mut highlight_cache = SyntaxHighlightCache::new();
    let mut viewport = Viewport::default();
    let mode = EditorMode::Select {
        selected_block,
        multi_block_selection: None,
        table_row_selection: None,
    };
    let mut renderer = ViewportRenderer::new(
        doc,
        &mode,
        &mut wrap_cache,
        &mut format_cache,
        &mut highlight_cache,
        &mut viewport,
        width,
        config,
        &link_index,
    );
    if let Some(locale) = locale {
        renderer.set_locale_for_tests(locale);
    }
    if let Some(now) = now {
        renderer.set_clock_for_tests(now);
    }
    let projection = collect_tasks_overview_projection(doc, options(grouping));
    let layout = renderer.cockpit_layout(&projection);
    let (rows, cursor, had_error) = renderer.build_tasks_overview_visual_rows("Tasks", &projection);
    assert!(!had_error);
    let table = match layout {
        CockpitLayout::Table(table) => table,
        CockpitLayout::Compact => CockpitTableLayout {
            status_width: 0,
            task_width: 0,
            due_width: 0,
            time_width: 0,
            source_width: None,
        },
    };
    Cockpit {
        rows,
        cursor,
        layout,
        status_width: table.status_width,
        task_width: table.task_width,
        time_width: table.time_width,
        source_width: table.source_width.unwrap_or(0),
        indent: config.indent_width,
    }
}

/// Paint `rows` into a buffer of `buffer_width` with the viewport `area_width`.
pub(super) fn paint(
    rows: &[PageVisualRow],
    config: &VisualConfig,
    selected_block: Option<BlockId>,
    area_width: u16,
    buffer_width: u16,
) -> Buffer {
    let mut widget = PageViewportWidget::new(rows.to_vec(), None, false, config, 0);
    widget.set_selected_block(selected_block);
    let height = rows.len() as u16;
    let mut buffer = Buffer::empty(Rect::new(0, 0, buffer_width, height));
    Widget::render(widget, Rect::new(0, 0, area_width, height), &mut buffer);
    buffer
}

/// Painted symbols of `width` cells starting at `x` in line `y`.
pub(super) fn cells(buffer: &Buffer, y: usize, x: usize, width: usize) -> String {
    (x..x + width)
        .map(|x| buffer[(x as u16, y as u16)].symbol().to_string())
        .collect()
}

pub(super) fn first_row_index(rows: &[PageVisualRow], block: BlockId) -> usize {
    rows.iter()
        .position(|row| matches!(row, PageVisualRow::Content(content) if content.block_id == block))
        .expect("task row")
}

pub(super) fn row_indices(rows: &[PageVisualRow], block: BlockId) -> Vec<usize> {
    rows.iter()
        .enumerate()
        .filter(
            |(_, row)| matches!(row, PageVisualRow::Content(content) if content.block_id == block),
        )
        .map(|(index, _)| index)
        .collect()
}

pub(super) struct Markers {
    pub(super) doc: Document,
    pub(super) high: BlockId,
    pub(super) normal: BlockId,
    pub(super) low: BlockId,
    pub(super) absent: BlockId,
    pub(super) bad_priority: BlockId,
    pub(super) bad_due: BlockId,
    pub(super) done: BlockId,
}

pub(super) fn markers() -> Markers {
    let mut doc = Document::new();
    let work = PageKey::from_name("Work");
    let home = PageKey::from_name("Home");
    doc.get_or_create_page("Work".to_string());
    doc.get_or_create_page("Home".to_string());
    let mut add = |page: &PageKey, text: &str| {
        let block = doc.create_block_with_text(text);
        doc.add_root_block_to_page(page, block);
        block
    };
    let high = add(&work, "TODO High task\npriority:: high\ndue:: 2026-10-27");
    let normal = add(&work, "DOING Normal task\npriority:: normal");
    let low = add(&home, "TODO Low task\npriority:: low\ndue:: [[2026-10-20]]");
    let absent = add(&home, "TODO Plain task");
    let bad_priority = add(&work, "TODO Bad priority\npriority:: urgent");
    let bad_due = add(&home, "DOING Bad due\ndue:: 2026-02-30");
    let done = add(&work, "DONE Done task\ndue:: 2026-10-28");
    Markers {
        doc,
        high,
        normal,
        low,
        absent,
        bad_priority,
        bad_due,
        done,
    }
}

#[test]
fn task_rows_show_priority_status_task_due_and_source_columns() {
    let fixture = markers();
    let config = config();
    for grouping in [
        TasksOverviewGrouping::Date,
        TasksOverviewGrouping::SourcePage,
    ] {
        let cockpit = build(&fixture.doc, &config, grouping, None, WIDTH);
        assert_eq!(cockpit.status_width, 6, "\"Status\" is wider than DOING");
        assert_eq!(
            cockpit.source_width, 6,
            "\"Source\" is wider than Work/Home"
        );
        assert_eq!(cockpit.source_x() + cockpit.source_width, WIDTH);
        let buffer = paint(&cockpit.rows, &config, None, WIDTH as u16, WIDTH as u16);

        let expected = [
            (fixture.high, "↑", "TODO", "High task", "2026-10-27", "Work"),
            (fixture.normal, " ", "DOING", "Normal task", "", "Work"),
            (fixture.low, "↓", "TODO", "Low task", "2026-10-20", "Home"),
            (fixture.absent, " ", "TODO", "Plain task", "", "Home"),
            (
                fixture.bad_priority,
                "?",
                "TODO",
                "Bad priority",
                "",
                "Work",
            ),
            (fixture.bad_due, " ", "DOING", "Bad due", "!", "Home"),
            (fixture.done, " ", "DONE", "Done task", "2026-10-28", "Work"),
        ];
        for (block, priority, status, task, due, source) in expected {
            let y = first_row_index(&cockpit.rows, block);
            let line = get_buffer_line(&buffer, y as u16);
            assert_eq!(cells(&buffer, y, 0, cockpit.indent), "  ", "{line:?}");
            assert_eq!(
                cells(&buffer, y, cockpit.priority_x(), 1),
                priority,
                "{line:?}"
            );
            assert_eq!(cells(&buffer, y, cockpit.priority_x() + 1, 1), " ");
            assert_eq!(
                cells(&buffer, y, cockpit.status_x(), cockpit.status_width).trim_end(),
                status,
                "{line:?}"
            );
            assert_eq!(
                cells(&buffer, y, cockpit.text_x(), cockpit.text_width()).trim_end(),
                task,
                "{line:?}"
            );
            // The Task column starts with the standard bullet.
            assert_eq!(cells(&buffer, y, cockpit.task_x(), BULLET_WIDTH), "* ");
            assert_eq!(cells(&buffer, y, cockpit.due_x() - 1, 1), " ");
            assert_eq!(
                cells(&buffer, y, cockpit.due_x(), DUE_WIDTH).trim_end(),
                due,
                "{line:?}"
            );
            assert_eq!(cells(&buffer, y, cockpit.source_x() - 1, 1), " ");
            assert_eq!(
                cells(&buffer, y, cockpit.source_x(), cockpit.source_width).trim_end(),
                source,
                "{line:?}"
            );
            // No collapsed bullet and no secondary detail line.
            assert!(!line.contains(">>"), "{line:?}");
            // Only invalid property lines stay visible, on continuation rows.
            let continuation: Vec<String> = row_indices(&cockpit.rows, block)[1..]
                .iter()
                .map(|&y| cells(&buffer, y, cockpit.text_x(), cockpit.text_width()))
                .map(|text| text.trim_end().to_string())
                .collect();
            let expected_continuation: &[&str] = if block == fixture.bad_priority {
                &["priority:: urgent"]
            } else if block == fixture.bad_due {
                &["due:: 2026-02-30"]
            } else {
                &[]
            };
            assert_eq!(continuation, expected_continuation);
            assert!(!matches!(
                cockpit.rows.get(y + 1),
                Some(PageVisualRow::BacklinksHeader { text, .. }) if text.trim_start().starts_with("Source")
            ));
        }

        // Status keeps the keyword style; markers have their own style, and
        // the Source column is dimmed.
        let doing_y = first_row_index(&cockpit.rows, fixture.normal);
        let status_cell = &buffer[(cockpit.status_x() as u16, doing_y as u16)];
        assert_eq!(status_cell.fg, Color::Magenta);
        let warning_y = first_row_index(&cockpit.rows, fixture.bad_due);
        let warning_cell = &buffer[(cockpit.due_x() as u16, warning_y as u16)];
        assert_eq!(warning_cell.fg, Color::Yellow);
        let source_cell = &buffer[(cockpit.source_x() as u16, doing_y as u16)];
        assert!(source_cell.modifier.contains(Modifier::DIM));

        // Every task row sits one level inside its group header.
        for row in &cockpit.rows {
            if let PageVisualRow::Content(content) = row {
                assert_eq!(content.depth, 1);
                assert!(content.task_table.is_some());
            }
        }
    }
}

#[test]
fn time_column_fits_and_paints_between_due_and_source_with_source_identity() {
    let mut doc = Document::new();
    let page = PageKey::from_name("Work");
    doc.get_or_create_page("Work".to_string());
    let task = doc.create_block_with_text(
        "DONE Review\ndue:: 2026-10-27\ntime:: 2026-10-26T09:00:00+00:00 / 2026-10-26T10:00:00+00:00",
    );
    doc.add_root_block_to_page(&page, task);
    let visual = config();
    let cockpit = build(
        &doc,
        &visual,
        TasksOverviewGrouping::Date,
        Some(task),
        WIDTH,
    );
    let CockpitLayout::Table(layout) = cockpit.layout else {
        panic!("table expected")
    };
    assert_eq!(layout.time_width, 4);
    let header = cockpit
        .rows
        .iter()
        .find(|row| row.text().contains("Time"))
        .expect("header");
    let header_text = header.text();
    assert!(header_text.find("Due").unwrap() < header_text.find("Time").unwrap());
    assert!(header_text.find("Time").unwrap() < header_text.find("Source").unwrap());
    let buffer = paint(
        &cockpit.rows,
        &visual,
        Some(task),
        WIDTH as u16,
        WIDTH as u16,
    );
    let y = first_row_index(&cockpit.rows, task);
    assert_eq!(
        cells(&buffer, y, cockpit.due_x(), DUE_WIDTH).trim(),
        "2026-10-27"
    );
    assert_eq!(
        cells(&buffer, y, cockpit.time_x(), cockpit.time_width).trim(),
        "1h"
    );
    assert_eq!(
        cells(&buffer, y, cockpit.source_x(), cockpit.source_width).trim(),
        "Work"
    );
    let PageVisualRow::Content(row) = &cockpit.rows[y] else {
        unreachable!()
    };
    assert_eq!(row.block_id, task);
}

#[test]
fn table_running_and_paused_time_values_use_configured_colours() {
    let now = chrono::DateTime::parse_from_rfc3339("2026-10-26T10:00:00Z")
        .unwrap()
        .to_utc();
    let stamp = |instant: chrono::DateTime<chrono::Utc>| {
        format!("{}+00:00", instant.naive_utc().format("%Y-%m-%dT%H:%M:%S"))
    };
    let mut doc = Document::new();
    let page = PageKey::from_name("Work");
    doc.get_or_create_page("Work".to_string());
    let running = doc.create_block_with_text(&format!(
        "DOING Running\ndue:: 2026-10-27\npriority:: high\ntime:: {}",
        stamp(now - chrono::Duration::hours(2))
    ));
    let paused = doc.create_block_with_text(&format!(
        "DOING Paused\ntime:: {} / {}",
        stamp(now - chrono::Duration::hours(3)),
        stamp(now - chrono::Duration::hours(2))
    ));
    doc.add_root_block_to_page(&page, running);
    doc.add_root_block_to_page(&page, paused);
    let mut visual = config();
    visual.time_tracking.running_color = Color::Magenta;
    visual.time_tracking.paused_color = Color::Cyan;
    let cockpit = build_with_clock(
        &doc,
        &visual,
        TasksOverviewGrouping::SourcePage,
        Some(running),
        WIDTH,
        now,
    );
    let buffer = paint(
        &cockpit.rows,
        &visual,
        Some(running),
        WIDTH as u16,
        WIDTH as u16,
    );
    let running_y = first_row_index(&cockpit.rows, running);
    let paused_y = first_row_index(&cockpit.rows, paused);
    assert_eq!(
        cells(&buffer, running_y, cockpit.time_x(), cockpit.time_width).trim(),
        "> 2h"
    );
    assert_eq!(
        buffer[(cockpit.time_x() as u16, running_y as u16)].fg,
        Color::Magenta
    );
    assert_eq!(
        cells(&buffer, paused_y, cockpit.time_x(), cockpit.time_width).trim(),
        "|| 1h"
    );
    assert_eq!(
        buffer[(cockpit.time_x() as u16, paused_y as u16)].fg,
        Color::Cyan
    );
    assert_eq!(
        buffer[(cockpit.due_x() as u16, running_y as u16)].fg,
        Color::Reset
    );
    assert!(
        buffer[(cockpit.source_x() as u16, running_y as u16)]
            .modifier
            .contains(Modifier::DIM)
    );
}

#[test]
fn unrestricted_duration_keeps_time_when_source_drops_and_compacts_at_next_boundary() {
    let mut doc = Document::new();
    let page = PageKey::from_name("Work");
    doc.get_or_create_page("Work".to_string());
    let task = doc.create_block_with_text(
        "DONE Long duration\ntime:: 1900-01-01T00:00:00+00:00 / 2020-01-01T00:00:00+00:00",
    );
    doc.add_root_block_to_page(&page, task);
    let visual = config();

    for (locale, header_label) in [("en", "Time"), ("de", "Zeit")] {
        let wide = build_with_locale(
            &doc,
            &visual,
            TasksOverviewGrouping::SourcePage,
            Some(task),
            120,
            Some(locale),
        );
        let CockpitLayout::Table(wide_layout) = wide.layout else {
            panic!("wide table expected")
        };
        assert_eq!(
            wide_layout.time_width, 8,
            "duration width must not be capped"
        );
        let header = wide
            .rows
            .iter()
            .find_map(|row| {
                let text = row.text();
                text.contains(header_label).then_some(text)
            })
            .expect("localised Time header");
        let due_label = if locale == "en" { "Due" } else { "Fällig" };
        let source_label = if locale == "en" { "Source" } else { "Quelle" };
        assert!(header.find(due_label).unwrap() < header.find(header_label).unwrap());
        assert!(header.find(header_label).unwrap() < header.find(source_label).unwrap());

        let states: Vec<_> = (1..120)
            .map(|width| {
                let cockpit = build_with_locale(
                    &doc,
                    &visual,
                    TasksOverviewGrouping::SourcePage,
                    Some(task),
                    width,
                    Some(locale),
                );
                (width, cockpit)
            })
            .collect();
        let last_without_source = states
            .iter()
            .filter(|(_, cockpit)| {
                matches!(
                    cockpit.layout,
                    CockpitLayout::Table(CockpitTableLayout {
                        source_width: None,
                        ..
                    })
                )
            })
            .map(|(width, _)| *width)
            .max()
            .expect("a source-free table width");
        let no_source = &states
            .iter()
            .find(|(width, _)| *width == last_without_source)
            .unwrap()
            .1;
        let CockpitLayout::Table(layout) = no_source.layout else {
            panic!("table expected")
        };
        assert_eq!(layout.source_width, None);
        assert_eq!(layout.time_width, 8);
        let buffer = paint(
            &no_source.rows,
            &visual,
            Some(task),
            last_without_source as u16,
            last_without_source as u16,
        );
        let task_y = first_row_index(&no_source.rows, task);
        assert_eq!(
            cells(&buffer, task_y, no_source.time_x(), no_source.time_width).trim(),
            "1051896h"
        );
        assert!(no_source.time_x() + no_source.time_width <= last_without_source);
        assert!(
            matches!(
                states
                    .iter()
                    .find(|(width, _)| *width == last_without_source + 1)
                    .unwrap()
                    .1
                    .layout,
                CockpitLayout::Table(CockpitTableLayout {
                    source_width: Some(_),
                    ..
                })
            ),
            "Source returns only after Time remains fully present"
        );

        let first_table_width = states
            .iter()
            .filter(|(_, cockpit)| matches!(cockpit.layout, CockpitLayout::Table(_)))
            .map(|(width, _)| *width)
            .min()
            .expect("table boundary");
        assert!(
            matches!(
                states
                    .iter()
                    .find(|(width, _)| *width == first_table_width - 1)
                    .unwrap()
                    .1
                    .layout,
                CockpitLayout::Compact
            ),
            "compact layout follows the narrowest table width"
        );
    }
}

#[test]
fn wrapped_task_text_stays_inside_the_task_column() {
    let mut doc = Document::new();
    let page = PageKey::from_name("Work");
    doc.get_or_create_page("Work".to_string());
    let long = doc.create_block_with_text(&format!(
        "TODO {}\npriority:: high\ndue:: 2026-10-27",
        "word ".repeat(30).trim_end()
    ));
    doc.add_root_block_to_page(&page, long);
    let config = config();
    let cockpit = build(
        &doc,
        &config,
        TasksOverviewGrouping::Date,
        Some(long),
        WIDTH,
    );
    let buffer = paint(
        &cockpit.rows,
        &config,
        Some(long),
        WIDTH as u16,
        WIDTH as u16,
    );

    let indices = row_indices(&cockpit.rows, long);
    assert!(indices.len() >= 3, "long text wraps: {indices:?}");
    let first = indices[0];
    assert_eq!(cells(&buffer, first, cockpit.priority_x(), 1), "↑");
    assert_eq!(
        cells(&buffer, first, cockpit.due_x(), DUE_WIDTH),
        "2026-10-27"
    );
    let mut text = String::new();
    for &y in &indices {
        let task = cells(&buffer, y, cockpit.text_x(), cockpit.text_width());
        assert!(task.starts_with("word"), "row {y}: {task:?}");
        text.push_str(task.trim_end());
        text.push(' ');
        if y == first {
            continue;
        }
        // Continuation rows leave every other column blank, the bullet
        // included: wrapped text aligns with the text after the bullet.
        assert_eq!(cells(&buffer, y, 0, cockpit.text_x()).trim(), "");
        assert_eq!(
            cells(&buffer, y, cockpit.due_x() - 1, WIDTH - cockpit.due_x() + 1).trim(),
            ""
        );
    }
    assert_eq!(text.split_whitespace().count(), 30);

    // The selection highlight covers the whole table row of every visual row.
    for &y in &indices {
        for x in 0..WIDTH {
            assert_eq!(
                buffer[(x as u16, y as u16)].bg,
                config.selection_bg,
                "cell ({x}, {y})"
            );
        }
    }
}

#[test]
fn long_source_label_is_clipped_with_an_ellipsis() {
    let mut doc = Document::new();
    let name = "A very long source page name indeed";
    let page = PageKey::from_name(name);
    doc.get_or_create_page(name.to_string());
    let task = doc.create_block_with_text("TODO Task");
    doc.add_root_block_to_page(&page, task);
    let config = config();
    let cockpit = build(&doc, &config, TasksOverviewGrouping::Date, None, WIDTH);
    assert_eq!(cockpit.source_width, 24);
    let buffer = paint(&cockpit.rows, &config, None, WIDTH as u16, WIDTH as u16);
    let y = first_row_index(&cockpit.rows, task);
    assert_eq!(
        cells(&buffer, y, cockpit.source_x(), cockpit.source_width),
        "A very long source page…"
    );
}

#[test]
fn one_column_header_sits_above_the_first_group_and_none_when_empty() {
    let fixture = markers();
    let config = config();
    for grouping in [
        TasksOverviewGrouping::Date,
        TasksOverviewGrouping::SourcePage,
    ] {
        let cockpit = build(&fixture.doc, &config, grouping, None, WIDTH);
        let first_group = cockpit
            .rows
            .iter()
            .position(|row| {
                matches!(row, PageVisualRow::BacklinksHeader { .. } if !row.text().contains("Status"))
            })
            .expect("group header");
        let headers: Vec<usize> = cockpit
            .rows
            .iter()
            .enumerate()
            .filter(|(_, row)| {
                row.text()
                    .contains(rust_i18n::t!("tasks_overview.column.due").as_ref())
            })
            .map(|(index, _)| index)
            .collect();
        assert_eq!(headers.len(), 1, "{:?}", cockpit.rows);
        let header = headers[0];
        assert_eq!(header + 1, first_group);
        assert!(
            cockpit.rows[..header]
                .iter()
                .all(|row| matches!(row, PageVisualRow::PageHeader { .. }))
        );
        let PageVisualRow::BacklinksHeader {
            text,
            is_section_header,
            ..
        } = &cockpit.rows[header]
        else {
            panic!("column header row: {:?}", cockpit.rows[header]);
        };
        assert!(!is_section_header);
        let label_at = |key: &str, x: usize| {
            let label = rust_i18n::t!(key).to_string();
            assert_eq!(
                text.get(x..x + label.len()),
                Some(label.as_str()),
                "{text:?}"
            );
        };
        assert_eq!(&text[..cockpit.status_x()], " ".repeat(cockpit.status_x()));
        label_at("tasks_overview.column.status", cockpit.status_x());
        label_at("tasks_overview.column.task", cockpit.task_x());
        label_at("tasks_overview.column.due", cockpit.due_x());
        label_at("tasks_overview.column.source", cockpit.source_x());
    }

    let mut empty = Document::new();
    empty.get_or_create_page("Work".to_string());
    let cockpit = build(&empty, &config, TasksOverviewGrouping::Date, None, WIDTH);
    assert!(
        cockpit
            .rows
            .iter()
            .all(|row| matches!(row, PageVisualRow::PageHeader { .. })),
        "{:?}",
        cockpit.rows
    );
}

#[test]
fn column_header_is_not_selectable_and_task_rows_map_to_their_source_block() {
    let mut doc = Document::new();
    let page = PageKey::from_name("Work");
    doc.get_or_create_page("Work".to_string());
    let first = doc.create_block_with_text("TODO First");
    let long = doc.create_block_with_text(&format!("DOING {}", "word ".repeat(30).trim_end()));
    doc.add_root_block_to_page(&page, first);
    doc.add_root_block_to_page(&page, long);
    let config = config();
    let cockpit = build(
        &doc,
        &config,
        TasksOverviewGrouping::SourcePage,
        Some(long),
        WIDTH,
    );
    let rows = &cockpit.rows;
    let area = Rect::new(0, 0, WIDTH as u16, rows.len() as u16);

    // The cursor sits on the first visual row of the selected task.
    let long_rows = row_indices(rows, long);
    assert_eq!(cockpit.cursor, Some((long_rows[0], 0)));

    for (index, row) in rows.iter().enumerate() {
        let hit = screen_to_page_visual_row_index(index as u16, area, 0, rows);
        match row {
            PageVisualRow::Content(content) => {
                assert_eq!(hit, Some(index));
                let task_x = cockpit.text_x() as u16;
                assert_eq!(
                    page_visual_row_to_document_position(row, task_x + 3, &config),
                    Some((content.block_id, content.line_index, 3))
                );
                // Hits on the Priority/Status cells map to the text start.
                assert_eq!(
                    page_visual_row_to_document_position(row, 2, &config),
                    Some((content.block_id, content.line_index, 0))
                );
            }
            _ => {
                assert_eq!(hit, None, "row {index} is not selectable: {row:?}");
                assert_eq!(page_visual_row_to_document_position(row, 5, &config), None);
            }
        }
    }
    assert_eq!(
        rows.iter()
            .filter(|row| matches!(row, PageVisualRow::Content(c) if c.block_id == first))
            .count(),
        1
    );
    assert!(long_rows.len() > 1);
    for &index in &long_rows[1..] {
        let PageVisualRow::Content(content) = &rows[index] else {
            unreachable!()
        };
        assert_eq!(content.block_id, long);
    }
}

#[test]
fn narrow_viewport_never_paints_outside_its_area() {
    let fixture = markers();
    let config = config();
    let cockpit = build(&fixture.doc, &config, TasksOverviewGrouping::Date, None, 12);
    assert_eq!(cockpit.layout, CockpitLayout::Compact);
    let buffer = paint(&cockpit.rows, &config, Some(fixture.high), 12, 40);
    for y in 0..cockpit.rows.len() {
        assert_eq!(cells(&buffer, y, 12, 28).trim(), "", "line {y}");
    }
    assert!(
        cockpit
            .rows
            .iter()
            .any(|row| matches!(row, PageVisualRow::Content(c) if c.block_id == fixture.high))
    );
}

#[test]
fn task_with_empty_task_text_is_still_listed_with_its_cells() {
    let mut doc = Document::new();
    let page = PageKey::from_name("Work");
    doc.get_or_create_page("Work".to_string());
    let image_only =
        doc.create_block_with_text("TODO ![](x.png)\npriority:: high\ndue:: 2026-10-27");
    doc.add_root_block_to_page(&page, image_only);
    let config = config();
    let cockpit = build(
        &doc,
        &config,
        TasksOverviewGrouping::Date,
        Some(image_only),
        WIDTH,
    );
    let indices = row_indices(&cockpit.rows, image_only);
    assert_eq!(indices.len(), 1, "{:?}", cockpit.rows);
    assert_eq!(cockpit.cursor, Some((indices[0], 0)));
    let buffer = paint(&cockpit.rows, &config, None, WIDTH as u16, WIDTH as u16);
    let y = indices[0];
    assert_eq!(cells(&buffer, y, cockpit.priority_x(), 1), "↑");
    assert_eq!(cells(&buffer, y, cockpit.status_x(), 4), "TODO");
    assert_eq!(
        cells(&buffer, y, cockpit.text_x(), cockpit.text_width()).trim(),
        ""
    );
    assert_eq!(cells(&buffer, y, cockpit.task_x(), BULLET_WIDTH), "* ");
    assert_eq!(cells(&buffer, y, cockpit.due_x(), DUE_WIDTH), "2026-10-27");
    assert_eq!(cells(&buffer, y, cockpit.source_x(), 4), "Work");
}

/// Painted form of `text` from `cells`: each grapheme, then one blank cell per
/// extra column a wide grapheme covers.
fn painted(text: &str) -> String {
    use unicode_segmentation::UnicodeSegmentation;
    text.graphemes(true)
        .map(|grapheme| {
            let width = UnicodeWidthStr::width(grapheme);
            format!("{grapheme}{}", " ".repeat(width.saturating_sub(1)))
        })
        .collect()
}

#[test]
fn wide_and_zero_width_characters_never_overwrite_due_or_source_cells() {
    let mut doc = Document::new();
    let cjk_name = "東京都の非常に長いソースページの名前です";
    let combining_name = "Cafe\u{301} Notes";
    let cjk = PageKey::from_name(cjk_name);
    let combining = PageKey::from_name(combining_name);
    doc.get_or_create_page(cjk_name.to_string());
    doc.get_or_create_page(combining_name.to_string());
    let wide = doc.create_block_with_text(&format!(
        "TODO {}\npriority:: high\ndue:: 2026-10-27",
        "漢字".repeat(30)
    ));
    // NFD umlauts and ZWJ sequences: zero-width characters inside graphemes
    // the wrapper measures as one cell each.
    let nfd = doc.create_block_with_text(&format!(
        "DOING {} {}\ndue:: 2026-10-28",
        "a\u{308}o\u{308}u\u{308}".repeat(20),
        "x\u{200d}y".repeat(20)
    ));
    doc.add_root_block_to_page(&cjk, wide);
    doc.add_root_block_to_page(&combining, nfd);
    let config = config();
    let cockpit = build(&doc, &config, TasksOverviewGrouping::Date, None, WIDTH);
    assert_eq!(cockpit.source_width, 24);
    let buffer = paint(&cockpit.rows, &config, None, WIDTH as u16, WIDTH as u16);

    let clipped = "東京都の非常に長いソー…";
    assert_eq!(terminal_width(clipped), 23);
    for (block, due, source) in [
        (wide, "2026-10-27", clipped),
        (nfd, "2026-10-28", combining_name),
    ] {
        let indices = row_indices(&cockpit.rows, block);
        assert!(indices.len() > 1, "task text wraps: {indices:?}");
        let first = indices[0];
        let line = get_buffer_line(&buffer, first as u16);
        assert_eq!(
            cells(&buffer, first, cockpit.due_x() - 1, 1),
            " ",
            "{line:?}"
        );
        assert_eq!(
            cells(&buffer, first, cockpit.due_x(), DUE_WIDTH),
            due,
            "{line:?}"
        );
        assert_eq!(
            cells(&buffer, first, cockpit.source_x() - 1, 1),
            " ",
            "{line:?}"
        );
        let mut expected_source = painted(source);
        let padding = cockpit.source_width - terminal_width(source);
        expected_source.push_str(&" ".repeat(padding));
        assert_eq!(
            cells(&buffer, first, cockpit.source_x(), cockpit.source_width),
            expected_source,
            "{line:?}"
        );
        for &y in &indices[1..] {
            assert_eq!(
                cells(&buffer, y, cockpit.due_x() - 1, WIDTH - cockpit.due_x() + 1).trim(),
                "",
                "row {y}: {:?}",
                get_buffer_line(&buffer, y as u16)
            );
        }
    }

    // Wide characters: the painted Task column holds the complete task text.
    let mut wide_text = String::new();
    for y in row_indices(&cockpit.rows, wide) {
        let task = cells(&buffer, y, cockpit.text_x(), cockpit.text_width());
        wide_text.push_str(&task.split_whitespace().collect::<String>());
    }
    assert_eq!(wide_text, "漢字".repeat(30));
    // NFD/ZWJ text is only checked for intact columns above: the shared
    // painters give each zero-width character its own cell, so its
    // completeness depends on grapheme-aware painting (a separate task).
}

fn terminal_width(text: &str) -> usize {
    use unicode_segmentation::UnicodeSegmentation;
    text.graphemes(true).map(UnicodeWidthStr::width).sum()
}

#[test]
fn error_row_keeps_its_cells_and_confines_the_error_to_the_task_column() {
    let fixture = markers();
    let config = config();
    let cockpit = build(
        &fixture.doc,
        &config,
        TasksOverviewGrouping::Date,
        None,
        WIDTH,
    );
    let index = first_row_index(&cockpit.rows, fixture.high);
    let mut rows = cockpit.rows.clone();
    let PageVisualRow::Content(row) = &mut rows[index] else {
        unreachable!()
    };
    row.kind = VisualRowKind::ErrorPlaceholder;
    row.text = "render error ".repeat(10).into();
    let buffer = paint(&rows, &config, None, WIDTH as u16, WIDTH as u16);

    assert_eq!(cells(&buffer, index, cockpit.priority_x(), 1), "↑");
    assert_eq!(cells(&buffer, index, cockpit.status_x(), 4), "TODO");
    let task = cells(&buffer, index, cockpit.text_x(), cockpit.text_width());
    assert!(task.starts_with("render error"), "{task:?}");
    assert_eq!(cells(&buffer, index, cockpit.due_x() - 1, 1), " ");
    assert_eq!(
        cells(&buffer, index, cockpit.due_x(), DUE_WIDTH),
        "2026-10-27"
    );
    assert_eq!(cells(&buffer, index, cockpit.source_x(), 4), "Work");
}

#[test]
fn image_only_continuation_line_adds_no_blank_cockpit_row() {
    let mut doc = Document::new();
    let page = PageKey::from_name("Work");
    doc.get_or_create_page("Work".to_string());
    let task = doc.create_block_with_text(
        "TODO x
![](y.png)
due:: 2026-10-27",
    );
    doc.add_root_block_to_page(&page, task);
    let config = config();
    let cockpit = build(&doc, &config, TasksOverviewGrouping::Date, None, WIDTH);
    let indices = row_indices(&cockpit.rows, task);
    assert_eq!(indices.len(), 1, "{:?}", cockpit.rows);
    let buffer = paint(&cockpit.rows, &config, None, WIDTH as u16, WIDTH as u16);
    assert_eq!(
        cells(&buffer, indices[0], cockpit.text_x(), cockpit.text_width()).trim_end(),
        "x"
    );
    assert_eq!(
        cells(&buffer, indices[0], cockpit.due_x(), DUE_WIDTH),
        "2026-10-27"
    );
}

// Child subtrees and bullets (spec/180-task-cockpit.md §3.4/§3.5, TC-25, TC-26,
// TC-28).

struct Subtree {
    doc: Document,
    parent: BlockId,
    child: BlockId,
    grandchild: BlockId,
    nested: BlockId,
    nested_child: BlockId,
    image: BlockId,
    folded: BlockId,
    folded_child: BlockId,
}

fn subtree_fixture() -> Subtree {
    let mut doc = Document::new();
    let page = PageKey::from_name("Work");
    doc.get_or_create_page("Work".to_string());
    let parent = doc.create_block_with_text("TODO Parent task\ndue:: 2026-10-27\npriority:: high");
    let child = doc.create_block_with_text("Child note\nowner:: ann");
    let grandchild = doc.create_block_with_text("Grandchild");
    let nested = doc.create_block_with_text("TODO Nested task\ndue:: 2026-10-30\npriority:: low");
    let nested_child = doc.create_block_with_text("Below nested");
    let image = doc.create_block_with_text("![Diagram](x.png) after image");
    let folded = doc.create_block_with_text("TODO Folded task\ndue:: 2026-11-02");
    let folded_child = doc.create_block_with_text("Hidden child");
    doc.add_root_block_to_page(&page, parent);
    doc.add_root_block_to_page(&page, folded);
    doc.set_parent(&child, Some(parent));
    doc.set_parent(&grandchild, Some(child));
    doc.set_parent(&nested, Some(parent));
    doc.set_parent(&nested_child, Some(nested));
    doc.set_parent(&image, Some(parent));
    doc.set_parent(&folded_child, Some(folded));
    doc.get_block_mut(&folded).unwrap().collapsed = true;
    Subtree {
        doc,
        parent,
        child,
        grandchild,
        nested,
        nested_child,
        image,
        folded,
        folded_child,
    }
}

fn is_child(row: &PageVisualRow) -> bool {
    matches!(row, PageVisualRow::Content(content) if content.is_cockpit_child_row())
}

/// Indices of the task rows (not child rows) of `block`.
fn task_row_indices(rows: &[PageVisualRow], block: BlockId) -> Vec<usize> {
    row_indices(rows, block)
        .into_iter()
        .filter(|&index| !is_child(&rows[index]))
        .collect()
}

fn child_row_indices(rows: &[PageVisualRow], block: BlockId) -> Vec<usize> {
    row_indices(rows, block)
        .into_iter()
        .filter(|&index| is_child(&rows[index]))
        .collect()
}

#[test]
fn table_task_shows_its_subtree_in_the_task_column_with_blank_cells() {
    let fixture = subtree_fixture();
    let config = config();
    let cockpit = build(
        &fixture.doc,
        &config,
        TasksOverviewGrouping::Date,
        None,
        WIDTH,
    );
    assert!(matches!(cockpit.layout, CockpitLayout::Table(_)));
    let buffer = paint(&cockpit.rows, &config, None, WIDTH as u16, WIDTH as u16);
    let column = |y: usize| cells(&buffer, y, cockpit.task_x(), cockpit.task_width);

    // The task row starts with the bullet and keeps its cells.
    let parent_rows = task_row_indices(&cockpit.rows, fixture.parent);
    assert_eq!(parent_rows.len(), 1, "valid due/priority lines are hidden");
    assert_eq!(column(parent_rows[0]).trim_end(), "* Parent task");
    assert_eq!(cells(&buffer, parent_rows[0], cockpit.priority_x(), 1), "↑");

    // Descendants follow in document order, one level deeper per depth.
    let child_rows = child_row_indices(&cockpit.rows, fixture.child);
    assert_eq!(child_rows.len(), 2, "text row and property line");
    assert_eq!(column(child_rows[0]).trim_end(), "  * Child note");
    // Property lines of children stay visible, aligned after the bullet.
    assert_eq!(column(child_rows[1]).trim_end(), "    owner:: ann");
    let grandchild_rows = child_row_indices(&cockpit.rows, fixture.grandchild);
    assert_eq!(column(grandchild_rows[0]).trim_end(), "    * Grandchild");
    let order: Vec<BlockId> = cockpit
        .rows
        .iter()
        .filter_map(|row| match row {
            PageVisualRow::Content(content) if content.is_cockpit_child_row() => {
                Some(content.block_id)
            }
            _ => None,
        })
        .collect();
    let position = |block| order.iter().position(|&id| id == block).unwrap();
    assert!(position(fixture.child) < position(fixture.grandchild));
    assert!(position(fixture.grandchild) < position(fixture.nested));
    assert!(position(fixture.nested) < position(fixture.nested_child));
    assert!(position(fixture.nested_child) < position(fixture.image));

    // Priority, Status, Due and Source stay blank on child rows, and the rows
    // sit directly below the task text.
    for &y in child_rows.iter().chain(&grandchild_rows) {
        assert_eq!(cells(&buffer, y, 0, cockpit.task_x()).trim(), "", "row {y}");
        assert_eq!(
            cells(&buffer, y, cockpit.due_x() - 1, WIDTH - cockpit.due_x() + 1).trim(),
            "",
            "row {y}"
        );
    }
    assert_eq!(child_rows[0], parent_rows[0] + 1);
}

#[test]
fn child_task_properties_are_visible_and_a_nested_task_appears_twice() {
    let fixture = subtree_fixture();
    let config = config();
    let cockpit = build(
        &fixture.doc,
        &config,
        TasksOverviewGrouping::Date,
        None,
        WIDTH,
    );
    let buffer = paint(&cockpit.rows, &config, None, WIDTH as u16, WIDTH as u16);
    let column = |y: usize| cells(&buffer, y, cockpit.task_x(), cockpit.task_width);

    // As a child row the nested task keeps its status keyword and shows its
    // own due and priority lines.
    let child_rows = child_row_indices(&cockpit.rows, fixture.nested);
    assert_eq!(column(child_rows[0]).trim_end(), "  * TODO Nested task");
    assert_eq!(column(child_rows[1]).trim_end(), "    due:: 2026-10-30");
    assert_eq!(column(child_rows[2]).trim_end(), "    priority:: low");
    let below = child_row_indices(&cockpit.rows, fixture.nested_child);
    assert_eq!(
        column(below[0]).trim_end(),
        "    * Below nested",
        "its own descendants follow"
    );
    assert_eq!(
        cells(&buffer, child_rows[0], cockpit.status_x(), 5).trim(),
        ""
    );

    // As a task of its own it has a row with cells and hidden valid lines.
    let own_rows = task_row_indices(&cockpit.rows, fixture.nested);
    assert_eq!(own_rows.len(), 1);
    assert_eq!(column(own_rows[0]).trim_end(), "* Nested task");
    assert_eq!(cells(&buffer, own_rows[0], cockpit.status_x(), 4), "TODO");
    assert_eq!(cells(&buffer, own_rows[0], cockpit.priority_x(), 1), "↓");
    assert_eq!(
        cells(&buffer, own_rows[0], cockpit.due_x(), DUE_WIDTH),
        "2026-10-30"
    );
}

#[test]
fn collapsed_task_shows_no_children_and_a_collapsed_descendant_no_descendants() {
    let mut fixture = subtree_fixture();
    // Collapse the nested task below the parent as well.
    fixture
        .doc
        .get_block_mut(&fixture.nested)
        .unwrap()
        .collapsed = true;
    let config = config();
    let cockpit = build(
        &fixture.doc,
        &config,
        TasksOverviewGrouping::Date,
        None,
        WIDTH,
    );
    let buffer = paint(&cockpit.rows, &config, None, WIDTH as u16, WIDTH as u16);
    let column = |y: usize| cells(&buffer, y, cockpit.task_x(), cockpit.task_width);

    let folded = task_row_indices(&cockpit.rows, fixture.folded);
    assert_eq!(column(folded[0]).trim_end(), ">> Folded task");
    assert!(row_indices(&cockpit.rows, fixture.folded_child).is_empty());

    // The collapsed descendant shows the collapsed bullet, but not its child.
    let child_rows = child_row_indices(&cockpit.rows, fixture.nested);
    assert_eq!(column(child_rows[0]).trim_end(), "  >> TODO Nested task");
    assert!(row_indices(&cockpit.rows, fixture.nested_child).is_empty());
    // The nested task's own row also shows the collapsed bullet.
    let own = task_row_indices(&cockpit.rows, fixture.nested);
    assert_eq!(column(own[0]).trim_end(), ">> Nested task");
}

#[test]
fn child_image_embeds_are_text_placeholders() {
    let fixture = subtree_fixture();
    let config = config();
    let cockpit = build(
        &fixture.doc,
        &config,
        TasksOverviewGrouping::Date,
        None,
        WIDTH,
    );
    let buffer = paint(&cockpit.rows, &config, None, WIDTH as u16, WIDTH as u16);
    let rows = row_indices(&cockpit.rows, fixture.image);
    assert_eq!(rows.len(), 1, "no blank image rows: {rows:?}");
    let line = cells(&buffer, rows[0], cockpit.task_x(), cockpit.task_width);
    assert!(
        line.contains("Diagram") && line.contains("after image"),
        "{line:?}"
    );
    for row in &cockpit.rows {
        if let PageVisualRow::Content(content) = row {
            assert_ne!(content.kind, VisualRowKind::ImagePlaceholder);
            assert!(content.inline_images.is_empty());
        }
    }
}

#[test]
fn cursor_and_highlight_use_the_task_row_of_a_nested_task_only() {
    let fixture = subtree_fixture();
    let config = config();
    let cockpit = build(
        &fixture.doc,
        &config,
        TasksOverviewGrouping::Date,
        Some(fixture.nested),
        WIDTH,
    );
    // The nested task's child row (in the parent's subtree) comes first.
    let child_rows = child_row_indices(&cockpit.rows, fixture.nested);
    let own_rows = task_row_indices(&cockpit.rows, fixture.nested);
    assert!(child_rows[0] < own_rows[0]);
    assert_eq!(cockpit.cursor, Some((own_rows[0], 0)));

    let buffer = paint(
        &cockpit.rows,
        &config,
        Some(fixture.nested),
        WIDTH as u16,
        WIDTH as u16,
    );
    for &y in &child_rows {
        assert_ne!(
            buffer[(cockpit.task_x() as u16, y as u16)].bg,
            config.selection_bg,
            "child row {y} must not be highlighted"
        );
    }
    for &y in &own_rows {
        assert_eq!(
            buffer[(cockpit.task_x() as u16, y as u16)].bg,
            config.selection_bg
        );
    }
    // Selecting the parent never highlights its subtree rows.
    let buffer = paint(
        &cockpit.rows,
        &config,
        Some(fixture.parent),
        WIDTH as u16,
        WIDTH as u16,
    );
    for y in child_row_indices(&cockpit.rows, fixture.child) {
        assert_ne!(
            buffer[(cockpit.task_x() as u16, y as u16)].bg,
            config.selection_bg
        );
    }
}

#[test]
fn compact_layout_shows_the_subtree_below_the_detail_line_one_level_deeper() {
    let fixture = subtree_fixture();
    let config = config();
    let cockpit = build(&fixture.doc, &config, TasksOverviewGrouping::Date, None, 30);
    assert_eq!(cockpit.layout, CockpitLayout::Compact);
    let buffer = paint(&cockpit.rows, &config, None, 30, 30);

    let parent_rows = task_row_indices(&cockpit.rows, fixture.parent);
    assert_eq!(parent_rows.len(), 1);
    let detail = parent_rows[0] + 1;
    assert!(matches!(
        cockpit.rows[detail],
        PageVisualRow::StyledBacklinksHeader { .. }
    ));
    let child = child_row_indices(&cockpit.rows, fixture.child);
    assert!(child[0] > detail);
    let line = |y: usize| get_buffer_line(&buffer, y as u16);
    // The task text sits at the presentation indentation; the subtree one
    // level deeper, with its own bullets.
    assert_eq!(line(parent_rows[0]).trim_end(), "  * TODO Parent task");
    assert_eq!(line(child[0]).trim_end(), "    * Child note");
    assert_eq!(line(child[1]).trim_end(), "      owner:: ann");
    let grandchild = child_row_indices(&cockpit.rows, fixture.grandchild);
    assert_eq!(line(grandchild[0]).trim_end(), "      * Grandchild");

    // A nested task keeps its own plain task row with a bullet even when its
    // child row comes directly before it.
    let own = task_row_indices(&cockpit.rows, fixture.nested);
    assert_eq!(own.len(), 1);
    assert!(line(own[0]).trim_end().starts_with("  * TODO Nested task"));

    // A collapsed task shows no children.
    let folded = task_row_indices(&cockpit.rows, fixture.folded);
    assert!(
        line(folded[0])
            .trim_end()
            .starts_with("  >> TODO Folded task")
    );
    assert!(row_indices(&cockpit.rows, fixture.folded_child).is_empty());
}

#[test]
fn cockpit_collapse_undo_redo_update_rendered_bullet_and_subtree() {
    use crate::core::commands::{Command, CommandExecutor, EditorMode};
    use crate::core::cursor::Cursor;
    use std::cell::RefCell;
    use std::rc::Rc;

    let fixture = subtree_fixture();
    let mut executor = CommandExecutor::with_document_and_cursor(
        fixture.doc,
        Cursor::new(fixture.parent, 0),
        Rc::new(RefCell::new(crate::core::index::LinkIndex::new())),
        1000,
    );
    assert!(executor.execute(Command::OpenTasksOverview).success);
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(fixture.parent),
        multi_block_selection: None,
        table_row_selection: None,
    });
    let config = config();
    let state = |executor: &CommandExecutor| {
        let cockpit = build(
            &executor.document,
            &config,
            TasksOverviewGrouping::Date,
            None,
            WIDTH,
        );
        let buffer = paint(&cockpit.rows, &config, None, WIDTH as u16, WIDTH as u16);
        let row = task_row_indices(&cockpit.rows, fixture.parent)[0];
        let text = cells(&buffer, row, cockpit.task_x(), cockpit.task_width);
        let children = child_row_indices(&cockpit.rows, fixture.child).len();
        (text.trim_end().to_string(), children)
    };

    assert_eq!(state(&executor), ("* Parent task".to_string(), 2));
    assert!(executor.execute(Command::CollapseBlock).success);
    assert_eq!(state(&executor), (">> Parent task".to_string(), 0));
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(state(&executor), ("* Parent task".to_string(), 2));
    assert!(executor.execute(Command::Redo).success);
    assert_eq!(state(&executor), (">> Parent task".to_string(), 0));
    assert!(executor.execute(Command::ExpandBlock).success);
    assert_eq!(state(&executor), ("* Parent task".to_string(), 2));
}

#[test]
fn image_only_child_keeps_its_bullet_row_above_its_descendants() {
    let mut doc = Document::new();
    let page = PageKey::from_name("Work");
    doc.get_or_create_page("Work".to_string());
    let task = doc.create_block_with_text("TODO Parent");
    let image = doc.create_block_with_text("![](x.png)");
    let below = doc.create_block_with_text("Below image");
    doc.add_root_block_to_page(&page, task);
    doc.set_parent(&image, Some(task));
    doc.set_parent(&below, Some(image));
    let config = config();
    let cockpit = build(&doc, &config, TasksOverviewGrouping::Date, None, WIDTH);
    let buffer = paint(&cockpit.rows, &config, None, WIDTH as u16, WIDTH as u16);
    let image_rows = child_row_indices(&cockpit.rows, image);
    assert_eq!(image_rows.len(), 1, "{:?}", cockpit.rows);
    let column = |y: usize| cells(&buffer, y, cockpit.task_x(), cockpit.task_width);
    assert_eq!(column(image_rows[0]).trim_end(), "  *");
    let below_rows = child_row_indices(&cockpit.rows, below);
    assert_eq!(below_rows[0], image_rows[0] + 1);
    assert_eq!(column(below_rows[0]).trim_end(), "    * Below image");
}

#[test]
fn callout_child_of_a_task_shows_its_stored_text() {
    let mut doc = Document::new();
    let page = PageKey::from_name("Work");
    doc.get_or_create_page("Work".to_string());
    let parent = doc.create_block_with_text("TODO Parent task\ndue:: 2026-10-27");
    let child = doc.create_block_with_text("WARNING: careful");
    doc.add_root_block_to_page(&page, parent);
    doc.set_parent(&child, Some(parent));
    let config = config();
    let cockpit = build(&doc, &config, TasksOverviewGrouping::Date, None, WIDTH);
    let buffer = paint(&cockpit.rows, &config, None, WIDTH as u16, WIDTH as u16);

    let rows = child_row_indices(&cockpit.rows, child);
    assert_eq!(rows.len(), 1);
    assert_eq!(
        cells(&buffer, rows[0], cockpit.task_x(), cockpit.task_width).trim_end(),
        "  * WARNING: careful"
    );
}
