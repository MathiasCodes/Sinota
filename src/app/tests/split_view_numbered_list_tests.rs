//! Both Split View panes renumber a list that grows from 9 to 10 items
//! (`spec/194-numbered-lists.md` §4.2 and NL-10).

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::layout::{Constraint, Direction, Layout, Rect};

use crate::app::entry_helpers::effective_wrap_width;
use crate::app::runtime::render_cycle::{
    RenderCycleContext, process_render_cycle, split_view_layout,
};
use crate::app::runtime::state::AppRuntimeState;
use crate::core::commands::{Command, CommandExecutor, EditorMode};
use crate::core::config::AppConfig;
use crate::core::document::PageKey;
use crate::core::index::LinkIndex;
use crate::core::view_state::ViewTarget;
use crate::ui::inline_images::{
    InlineImageBgLoader, InlineImageProtocolCache, InlineImageRenderMachine,
};
use crate::ui::tui::Keymap;

fn rows_in_area(terminal: &Terminal<TestBackend>, area: Rect) -> Vec<String> {
    let buffer = terminal.backend().buffer();
    (area.y..area.bottom())
        .map(|y| {
            (area.x..area.right())
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
                .trim_end()
                .to_string()
        })
        .collect()
}

#[test]
fn both_panes_renumber_when_the_list_grows_from_nine_to_ten_items() {
    const WIDTH: u16 = 80;
    const HEIGHT: u16 = 24;
    let viewport_area = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(1), Constraint::Length(3)])
        .split(Rect::new(0, 0, WIDTH, HEIGHT))[0];
    let (primary_area, _, reference_area) =
        split_view_layout(viewport_area).expect("test width should show Split View");

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
    let page = PageKey::from_name("Numbered");
    executor.document.get_or_create_page("Numbered".to_string());
    executor
        .document
        .add_property_block(&page, "list:: numbered")
        .unwrap();
    let mut last = None;
    for number in 1..=9 {
        let block = executor
            .document
            .create_block_with_text(&format!("item {number}"));
        assert!(executor.document.add_root_block_to_page(&page, block));
        last = Some(block);
    }
    assert!(
        executor
            .execute(Command::OpenPageByName {
                query: "Numbered".into(),
            })
            .success
    );
    assert!(
        executor
            .execute(Command::OpenInReferencePane {
                target: ViewTarget::SinglePage(page),
            })
            .success
    );

    let mut config = AppConfig::default();
    config.visual.page_header.enabled = false;
    config.reload.enabled = false;
    let mut runtime_state = AppRuntimeState::new_with_workspace_watch(
        &config,
        config.visual.clone(),
        Path::new("/tmp"),
        &executor,
        false,
    );
    runtime_state.workspace_ready = true;
    let mut terminal = Terminal::new(TestBackend::new(WIDTH, HEIGHT)).unwrap();
    let keymap = Keymap::arrow_first();
    let mut quick_open = Default::default();
    let mut command_list = Default::default();
    let workspace_switcher = crate::ui::workspace_switcher::WorkspaceSwitcherState::new();
    let rename_page_dialog = crate::ui::page_lifecycle_dialog::RenamePageDialogState::new();
    let delete_page_dialog = crate::ui::page_lifecycle_dialog::DeletePageDialogState::new();
    let move_page_dialog = crate::ui::page_lifecycle_dialog::MovePageToWorkspaceDialogState::new();
    let mut protocol_cache = InlineImageProtocolCache::new();
    let mut image_loader = InlineImageBgLoader::new();
    let mut image_commands = Vec::new();
    let image_machine = InlineImageRenderMachine::Disabled;
    let autocomplete_ui = Default::default();
    let mut render = |terminal: &mut Terminal<TestBackend>,
                      executor: &mut CommandExecutor,
                      runtime_state: &mut AppRuntimeState| {
        process_render_cycle(
            terminal,
            RenderCycleContext {
                config: &config,
                workspace_dir: Path::new("/tmp"),
                current_wrap_width: effective_wrap_width(WIDTH, &config.editor),
                inline_image_machine: &image_machine,
                inline_image_protocol_cache: &mut protocol_cache,
                inline_image_bg_loader: &mut image_loader,
                last_inline_image_commands: &mut image_commands,
                link_index: &link_index,
                executor,
                runtime_state,
                keymap: &keymap,
                quick_open: &mut quick_open,
                command_list: &mut command_list,
                table_editor: None,
                workspace_switcher: &workspace_switcher,
                rename_page_dialog: &rename_page_dialog,
                delete_page_dialog: &delete_page_dialog,
                move_page_dialog: &move_page_dialog,
                autocomplete_ui: &autocomplete_ui,
                git_worker: None,
            },
        )
        .expect("Split View render should succeed");
    };
    let assert_pane = |terminal: &Terminal<TestBackend>, area: Rect, expected: &str| {
        let rows = rows_in_area(terminal, area);
        assert!(
            rows.iter().any(|row| row == expected),
            "{expected:?} missing in {rows:?}"
        );
    };

    render(&mut terminal, &mut executor, &mut runtime_state);
    for area in [primary_area, reference_area] {
        assert_pane(&terminal, area, "1. item 1");
        assert_pane(&terminal, area, "9. item 9");
    }

    executor.set_editor_mode(EditorMode::Select {
        selected_block: last,
        multi_block_selection: None,
        table_row_selection: None,
    });
    for command in [
        Command::EnterEditFromSelection,
        Command::SplitBlock,
        Command::InsertText {
            text: "item 10".into(),
        },
    ] {
        // Applies the invalidations of the command as the event loop does.
        crate::app::runtime::command_execution::integrate_follow_up_command(
            &command,
            &mut executor,
            &mut runtime_state,
        );
    }
    render(&mut terminal, &mut executor, &mut runtime_state);
    for area in [primary_area, reference_area] {
        assert_pane(&terminal, area, " 1. item 1");
        assert_pane(&terminal, area, " 9. item 9");
        assert_pane(&terminal, area, "10. item 10");
    }
}
