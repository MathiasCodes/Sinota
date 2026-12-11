use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::style::Modifier;

use crate::app::runtime::render_cycle::{RenderCycleContext, process_render_cycle};
use crate::app::runtime::state::AppRuntimeState;
use crate::core::commands::test_helpers::{set_cursor, set_selected_block};
use crate::core::commands::{Command, CommandExecutor};
use crate::core::config::AppConfig;
use crate::core::document::PageKey;
use crate::core::index::LinkIndex;
use crate::ui::command_list::CommandListState;
use crate::ui::inline_images::{
    InlineImageBgLoader, InlineImageProtocolCache, InlineImageRenderMachine,
};
use crate::ui::page_lifecycle_dialog::{
    DeletePageDialogState, MovePageToWorkspaceDialogState, RenamePageDialogState,
};
use crate::ui::quick_open::QuickOpenState;
use crate::ui::tui::Keymap;
use crate::ui::workspace_switcher::WorkspaceSwitcherState;

#[test]
fn full_render_cycle_keeps_focused_block_query_raw_edit_text_ununderlined_after_result_frame() {
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
    let query = "{{query\nFROM blocks\nWHERE block.tags HAS \"Link\"\nSELECT block.link \"[[Roadmap]] #Link https://example.test\", block.page \"Page\"\nVIEW LIST\n}}";
    let query_block_id = executor
        .editor_mode()
        .cursor()
        .expect("default executor should start in edit mode")
        .block_id;
    executor.execute(Command::InsertText {
        text: query.to_string(),
    });

    let source_page = PageKey::from_name("Roadmap");
    executor.document.get_or_create_page("Roadmap".to_string());
    let source_block = executor
        .document
        .create_block_with_text("Source [[Roadmap]] #Link #Tag https://example.test");
    executor
        .document
        .add_root_block_to_page(&source_page, source_block);

    let sibling = executor.document.create_block_with_text("Focus anchor");
    executor
        .document
        .add_root_block_to_page(&PageKey::from_name("default"), sibling);

    let mut config = AppConfig::default();
    config.visual.page_header.enabled = false;
    config.visual.links.page.underlined = true;
    config.visual.links.block_ref.underlined = true;
    config.visual.links.external.underlined = true;
    config.visual.tags.underlined = true;
    config.reload.enabled = false;

    let mut runtime_state =
        AppRuntimeState::new(&config, config.visual.clone(), Path::new("/tmp"), &executor);
    let backend = TestBackend::new(120, 24);
    let mut terminal = Terminal::new(backend).expect("terminal should initialize");
    let keymap = Keymap::arrow_first();
    let mut quick_open = QuickOpenState::default();
    let mut command_list = CommandListState::default();
    let workspace_switcher = WorkspaceSwitcherState::new();
    let rename_page_dialog = RenamePageDialogState::new();
    let delete_page_dialog = DeletePageDialogState::new();
    let move_page_dialog = MovePageToWorkspaceDialogState::new();
    let mut inline_image_protocol_cache = InlineImageProtocolCache::new();
    let mut inline_image_bg_loader = InlineImageBgLoader::new();
    let mut last_inline_image_commands = Vec::new();
    let inline_image_machine = InlineImageRenderMachine::Disabled;
    let autocomplete_ui = Default::default();

    set_selected_block(&mut executor, Some(sibling));
    process_render_cycle(
        &mut terminal,
        RenderCycleContext {
            config: &config,
            workspace_dir: Path::new("/tmp"),
            current_wrap_width: 120,
            inline_image_machine: &inline_image_machine,
            inline_image_protocol_cache: &mut inline_image_protocol_cache,
            inline_image_bg_loader: &mut inline_image_bg_loader,
            last_inline_image_commands: &mut last_inline_image_commands,
            link_index: &link_index,
            executor: &mut executor,
            runtime_state: &mut runtime_state,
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
    .expect("initial result render should succeed");

    set_cursor(
        &mut executor,
        query_block_id,
        query.find("block.link").expect("query contains block.link"),
    );
    process_render_cycle(
        &mut terminal,
        RenderCycleContext {
            config: &config,
            workspace_dir: Path::new("/tmp"),
            current_wrap_width: 120,
            inline_image_machine: &inline_image_machine,
            inline_image_protocol_cache: &mut inline_image_protocol_cache,
            inline_image_bg_loader: &mut inline_image_bg_loader,
            last_inline_image_commands: &mut last_inline_image_commands,
            link_index: &link_index,
            executor: &mut executor,
            runtime_state: &mut runtime_state,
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
    .expect("focused edit render should succeed");

    let buffer = terminal.backend().buffer();
    let raw_needles = [
        "block.link",
        "block.page",
        "[[Roadmap]]",
        "#Link",
        "https://example.test",
    ];
    let mut underlined_cells = Vec::new();
    for needle in raw_needles {
        let mut found = false;
        for y in 0..buffer.area.height {
            let line = crate::ui::test_utils::get_buffer_line(buffer, y);
            if let Some(start) = line.find(needle) {
                found = true;
                for x in start..start + needle.len() {
                    let cell = buffer
                        .cell((x as u16, y))
                        .unwrap_or_else(|| panic!("expected cell for {needle} at x={x} y={y}"));
                    if cell.modifier.contains(Modifier::UNDERLINED) {
                        underlined_cells.push(format!(
                            "{needle:?} at x={x} y={y} symbol={:?} fg={:?} bg={:?} line={line:?}",
                            cell.symbol(),
                            cell.fg,
                            cell.bg
                        ));
                    }
                }
            }
        }
        assert!(
            found,
            "expected focused raw query text to contain {needle:?}; rendered buffer:\n{}",
            (0..buffer.area.height)
                .map(|y| crate::ui::test_utils::get_buffer_line(buffer, y))
                .collect::<Vec<_>>()
                .join("\n")
        );
    }

    assert!(
        underlined_cells.is_empty(),
        "focused raw query text retained underline after full render-cycle result-to-edit transition: {underlined_cells:#?}"
    );
}
