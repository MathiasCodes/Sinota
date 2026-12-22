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

fn draw_cockpit(
    terminal: &mut Terminal<TestBackend>,
    executor: &mut CommandExecutor,
    runtime: &mut AppRuntimeState,
    config: &AppConfig,
    link_index: &Rc<RefCell<LinkIndex>>,
    width: u16,
) -> String {
    let area = Rect::new(0, 0, width, HEIGHT);
    let wrap_width = effective_wrap_width(width, &config.editor);
    executor.set_wrap_width(wrap_width);
    terminal
        .draw(|frame| {
            let _ = test_render_viewport_content(
                frame,
                area,
                TestViewportRenderContext {
                    config,
                    workspace_dir: Path::new("/tmp"),
                    current_wrap_width: wrap_width,
                    allow_prepared_rows_reuse: false,
                    source_reveal_block: None,
                    inline_image_machine: &InlineImageRenderMachine::Disabled,
                    link_index,
                    executor,
                    runtime_state: runtime,
                },
            );
        })
        .unwrap();
    terminal
        .backend()
        .buffer()
        .content()
        .chunks(usize::from(width))
        .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

fn child_rows_of(runtime: &AppRuntimeState, block: BlockId) -> usize {
    runtime
        .last_page_rows
        .iter()
        .filter(|row| {
            matches!(row, PageVisualRow::Content(content)
                if content.block_id == block && content.is_cockpit_child_row())
        })
        .count()
}

/// Spec 180 §3.5, AC 8: the child subtree follows resizing, source edits on
/// the ordinary page, and Undo/Redo without stale rows.
#[test]
fn child_subtree_refreshes_after_resize_source_edit_and_undo() {
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
    let page = PageKey::from_name("Work");
    executor.document.get_or_create_page("Work".to_string());
    let task = executor.document.create_block_with_text("TODO Parent task");
    let child = executor.document.create_block_with_text("Child alpha");
    assert!(executor.document.add_root_block_to_page(&page, task));
    assert!(executor.document.set_parent(&child, Some(task)));
    assert!(executor.execute(Command::OpenTasksOverview).success);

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

    // Resizing re-wraps the subtree in both layouts.
    for width in [100, 40, 100] {
        let painted = draw_cockpit(
            &mut terminal,
            &mut executor,
            &mut runtime,
            &config,
            &link_index,
            width,
        );
        assert!(painted.contains("Child alpha"), "width {width}: {painted}");
        assert_eq!(child_rows_of(&runtime, child), 1, "width {width}");
    }

    // Edit the child on its ordinary source page.
    assert!(
        executor
            .execute(Command::OpenPageByName {
                query: "Work".to_string(),
            })
            .success
    );
    executor.set_editor_mode(EditorMode::Edit {
        cursor: crate::core::cursor::Cursor::new(child, "Child alpha".len()),
        char_selection: None,
    });
    assert!(
        executor
            .execute(Command::InsertText {
                text: " beta".to_string(),
            })
            .success
    );
    assert!(executor.execute(Command::OpenTasksOverview).success);
    let painted = draw_cockpit(
        &mut terminal,
        &mut executor,
        &mut runtime,
        &config,
        &link_index,
        100,
    );
    assert!(painted.contains("Child alpha beta"), "{painted}");

    // Undo restores the earlier subtree text.
    assert!(executor.execute(Command::Undo).success);
    let painted = draw_cockpit(
        &mut terminal,
        &mut executor,
        &mut runtime,
        &config,
        &link_index,
        100,
    );
    assert!(!painted.contains("Child alpha beta"), "{painted}");
    assert!(painted.contains("Child alpha"), "{painted}");
}
