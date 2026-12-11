//! Journal stream Select mode: selecting a Backlinks block whose source block
//! is also rendered as main content on an older loaded day keeps the viewport
//! on the Backlinks occurrence (spec/75-backlinks-ui.md §6.1, §6.3).

use super::*;
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use crate::core::index::LinkIndex;
use crate::core::view_mode::StreamCursorContext;
use crate::ui::inline_images::InlineImageRenderMachine;
use crate::ui::renderer::{StreamVisualRow, stream_visual_row_context};

const WIDTH: u16 = 100;
const HEIGHT: u16 = 20;

fn now_2026_11_25() -> chrono::DateTime<chrono::Utc> {
    chrono::DateTime::parse_from_rfc3339("2026-11-25T12:00:00+00:00")
        .unwrap()
        .with_timezone(&chrono::Utc)
}

/// Today has one block; yesterday links to today below enough filler that its
/// main-content occurrence lies far outside the first screen.
fn write_workspace(root: &Path) {
    let journals = root.join("journals");
    std::fs::create_dir_all(&journals).unwrap();
    std::fs::write(journals.join("2026_11_25.md"), "- Today\n").unwrap();
    let mut yesterday = String::new();
    for index in 0..30 {
        yesterday.push_str(&format!("- Filler {index}\n"));
    }
    yesterday.push_str("- Source links to [[2026-11-25]]\n");
    std::fs::write(journals.join("2026_11_24.md"), yesterday).unwrap();
}

fn dispatch(
    cmd: Command,
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
    config: &AppConfig,
) {
    let mut keymap = Keymap::arrow_first();
    let mut quick_open = QuickOpenState::new(20);
    let mut command_list = CommandListState::new();
    let mut workspace_switcher = WorkspaceSwitcherState::new();
    let mut rename_page_dialog = RenamePageDialogState::new();
    let mut delete_page_dialog = DeletePageDialogState::new();
    let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
    let mut should_render = false;
    let _ = dispatch_key_action(
        KeyAction::Command(cmd),
        &mut keymap,
        executor,
        runtime_state,
        &mut quick_open,
        &mut command_list,
        &mut workspace_switcher,
        &mut rename_page_dialog,
        &mut delete_page_dialog,
        &mut move_page_dialog,
        &[],
        Path::new("/tmp"),
        config,
        None,
        WIDTH as usize,
        &mut should_render,
    );
}

fn draw(
    terminal: &mut ratatui::Terminal<ratatui::backend::TestBackend>,
    config: &AppConfig,
    link_index: &Rc<RefCell<LinkIndex>>,
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
) {
    terminal
        .draw(|frame| {
            let _ = crate::app::runtime::render_cycle::test_render_viewport_content(
                frame,
                ratatui::layout::Rect::new(0, 0, WIDTH, HEIGHT),
                crate::app::runtime::render_cycle::TestViewportRenderContext {
                    config,
                    workspace_dir: Path::new("/tmp"),
                    current_wrap_width: WIDTH as usize,
                    allow_prepared_rows_reuse: false,
                    source_reveal_block: None,
                    inline_image_machine: &InlineImageRenderMachine::Disabled,
                    link_index,
                    executor,
                    runtime_state,
                },
            );
        })
        .unwrap();
}

#[test]
fn stream_select_backlink_with_older_loaded_source_keeps_backlink_in_view() {
    let workspace = tempfile::tempdir().unwrap();
    write_workspace(workspace.path());
    let mut config = AppConfig::default();
    config.reload.enabled = false;

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
    executor.document = crate::core::persistence::load_document(workspace.path(), &config).unwrap();
    link_index
        .borrow_mut()
        .rebuild_from_document(&executor.document);
    executor.set_clock_for_tests(now_2026_11_25, chrono::FixedOffset::east_opt(0).unwrap());
    let mut runtime_state =
        AppRuntimeState::new(&config, config.visual.clone(), workspace.path(), &executor);
    runtime_state.workspace_ready = true;
    let mut terminal =
        ratatui::Terminal::new(ratatui::backend::TestBackend::new(WIDTH, HEIGHT)).unwrap();

    for cmd in [
        Command::ToggleJournalStream,
        Command::EnterSelectionMode,
        Command::SelectNextBlock,
    ] {
        dispatch(cmd, &mut executor, &mut runtime_state, &config);
        draw(
            &mut terminal,
            &config,
            &link_index,
            &mut executor,
            &mut runtime_state,
        );
    }

    let selected = executor.selected_block().expect("a block is selected");
    let today_key = crate::core::document::PageKey::from_name("2026_11_25");
    let backlinks_context = StreamCursorContext::Backlinks {
        host_page_key: today_key,
    };
    assert_eq!(executor.stream_cursor_context(), &backlinks_context);

    let rows = &runtime_state.last_stream_rows;
    let occurrences: Vec<usize> = rows
        .iter()
        .enumerate()
        .filter_map(|(index, row)| match row {
            StreamVisualRow::Content(content)
                if content.block_id == selected && content.line_index == 0 =>
            {
                Some(index)
            }
            _ => None,
        })
        .collect();
    assert_eq!(occurrences.len(), 2, "backlink and main-content occurrence");
    let (backlink_row, main_row) = (occurrences[0], occurrences[1]);
    assert_eq!(
        stream_visual_row_context(backlink_row, rows),
        Some(backlinks_context)
    );

    let offset = runtime_state.viewport.scroll_offset();
    let visible = offset..offset + HEIGHT as usize;
    assert!(
        visible.contains(&backlink_row),
        "backlink row {backlink_row} must be visible at offset {offset}"
    );
    assert!(
        !visible.contains(&main_row),
        "main-content row {main_row} must not be scrolled into view (offset {offset})"
    );
}
