//! Task cockpit layout across viewport width changes
//! (spec/180-task-cockpit.md §3.4 narrow viewports, TC-24).

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::layout::Rect;

use crate::app::entry_helpers::effective_wrap_width;
use crate::app::runtime::render_cycle::{TestViewportRenderContext, test_render_viewport_content};
use crate::app::runtime::state::AppRuntimeState;
use crate::core::commands::{Command, CommandExecutor, EditorMode};
use crate::core::config::AppConfig;
use crate::core::document::{BlockId, PageKey};
use crate::core::index::LinkIndex;
use crate::ui::inline_images::InlineImageRenderMachine;
use crate::ui::renderer::PageVisualRow;

const HEIGHT: u16 = 8;

#[derive(Debug, PartialEq, Eq)]
enum Layout {
    TableWithSource,
    TableWithoutSource,
    Compact,
}

fn layout_of(rows: &[PageVisualRow]) -> Layout {
    let header = rows.iter().find_map(|row| match row {
        PageVisualRow::BacklinksHeader { text, .. }
            if text.contains(rust_i18n::t!("tasks_overview.column.due").as_ref()) =>
        {
            Some(text.as_str())
        }
        _ => None,
    });
    match header {
        Some(text) if text.contains(rust_i18n::t!("tasks_overview.column.source").as_ref()) => {
            Layout::TableWithSource
        }
        Some(_) => Layout::TableWithoutSource,
        None => Layout::Compact,
    }
}

#[test]
fn resizing_switches_cockpit_layout_and_keeps_the_selected_task_in_view() {
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
    let page = PageKey::from_name("Work");
    executor.document.get_or_create_page("Work".to_string());
    let tasks: Vec<BlockId> = (0..30)
        .map(|index| {
            let block = executor
                .document
                .create_block_with_text(&format!("TODO Task number {index:02}"));
            assert!(executor.document.add_root_block_to_page(&page, block));
            block
        })
        .collect();
    let selected = tasks[20];
    assert!(executor.execute(Command::OpenTasksOverview).success);
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(selected),
        multi_block_selection: None,
        table_row_selection: None,
    });

    let mut config = AppConfig::default();
    config.reload.enabled = false;
    let mut runtime = AppRuntimeState::new_with_workspace_watch(
        &config,
        config.visual.clone(),
        Path::new("/tmp"),
        &executor,
        false,
    );
    runtime.workspace_ready = true;
    let mut terminal = Terminal::new(TestBackend::new(100, HEIGHT)).unwrap();

    for (width, expected) in [
        (100, Layout::TableWithSource),
        (62, Layout::TableWithoutSource),
        (40, Layout::Compact),
        (62, Layout::TableWithoutSource),
        (100, Layout::TableWithSource),
    ] {
        let area = Rect::new(0, 0, width, HEIGHT);
        let wrap_width = effective_wrap_width(width, &config.editor);
        executor.set_wrap_width(wrap_width);
        terminal
            .draw(|frame| {
                let _ = test_render_viewport_content(
                    frame,
                    area,
                    TestViewportRenderContext {
                        config: &config,
                        workspace_dir: Path::new("/tmp"),
                        current_wrap_width: wrap_width,
                        allow_prepared_rows_reuse: false,
                        source_reveal_block: None,
                        inline_image_machine: &InlineImageRenderMachine::Disabled,
                        link_index: &link_index,
                        executor: &mut executor,
                        runtime_state: &mut runtime,
                    },
                );
            })
            .unwrap();

        let rows = &runtime.last_page_rows;
        assert_eq!(layout_of(rows), expected, "width {width}");
        assert_eq!(executor.selected_block(), Some(selected), "width {width}");
        let selected_row = rows
            .iter()
            .position(|row| {
                matches!(row, PageVisualRow::Content(content) if content.block_id == selected)
            })
            .expect("selected task row");
        let scroll = runtime.viewport.scroll_offset();
        assert!(
            (scroll..scroll + HEIGHT as usize).contains(&selected_row),
            "width {width}: row {selected_row} outside scroll window at {scroll}"
        );
        let painted: String = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|cell| cell.symbol())
            .collect();
        assert!(painted.contains("Task number 20"), "width {width}");
    }
}
