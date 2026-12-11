//! Regression tests: the painted offset is always clamped to the row count
//! (`spec/40-rendering-pipeline.md` §3.3).

use super::*;

use ratatui::Terminal;
use ratatui::backend::TestBackend;

use crate::core::commands::EditorMode;
use crate::core::document::PageKey;

const WIDTH: u16 = 40;
const HEIGHT: u16 = 10;
const STALE_OFFSET: usize = 500;

fn select_without_cursor(executor: &mut CommandExecutor) {
    executor.set_editor_mode(EditorMode::Select {
        selected_block: None,
        multi_block_selection: None,
        table_row_selection: None,
    });
}

fn draw(
    terminal: &mut Terminal<TestBackend>,
    config: &AppConfig,
    link_index: &Rc<RefCell<LinkIndex>>,
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
    allow_prepared_rows_reuse: bool,
) {
    terminal
        .draw(|frame| {
            render_viewport_content(
                frame,
                Rect::new(0, 0, WIDTH, HEIGHT),
                ViewportRenderContext {
                    config,
                    workspace_dir: Path::new("/tmp"),
                    current_wrap_width: WIDTH as usize,
                    allow_prepared_rows_reuse,
                    source_reveal_block: None,
                    inline_image_machine: &InlineImageRenderMachine::Disabled,
                    link_index,
                    executor,
                    runtime_state,
                },
            );
        })
        .expect("viewport should render");
}

fn buffer_text(terminal: &Terminal<TestBackend>) -> String {
    let buffer = terminal.backend().buffer();
    let mut text = String::new();
    for y in 0..buffer.area.height {
        for x in 0..buffer.area.width {
            text.push_str(buffer[(x, y)].symbol());
        }
        text.push('\n');
    }
    text
}

#[test]
fn journal_stream_with_stale_offset_paints_rows_and_stores_clamped_offset() {
    let mut config = AppConfig::default();
    config.reload.enabled = false;
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
    let date = chrono::NaiveDate::from_ymd_opt(2026, 7, 17).expect("valid date");
    let page = PageKey::from_name("2026_07_17");
    executor
        .document
        .get_or_create_page_with_key(page.clone(), "2026-07-17".to_string());
    let block = executor.document.create_block_with_text("stream entry");
    executor.document.add_root_block_to_page(&page, block);
    executor.view_mode = ViewMode::journal_stream(date);
    // No cursor row: cursor following cannot correct the stale offset.
    select_without_cursor(&mut executor);
    let mut runtime_state =
        AppRuntimeState::new(&config, config.visual.clone(), Path::new("/tmp"), &executor);
    // Offset left behind by a long previous page.
    runtime_state.viewport.set_scroll_offset(STALE_OFFSET);
    let mut terminal = Terminal::new(TestBackend::new(WIDTH, HEIGHT)).expect("terminal");

    draw(
        &mut terminal,
        &config,
        &link_index,
        &mut executor,
        &mut runtime_state,
        false,
    );

    let row_count = runtime_state.last_stream_rows.len();
    assert!(row_count < STALE_OFFSET);
    assert_eq!(
        runtime_state.viewport.scroll_offset(),
        row_count.saturating_sub(HEIGHT as usize)
    );
    assert!(buffer_text(&terminal).contains("stream entry"));
}

fn scrolled_single_page() -> (
    AppConfig,
    Rc<RefCell<LinkIndex>>,
    CommandExecutor,
    AppRuntimeState,
) {
    let mut config = AppConfig::default();
    config.visual.page_header.enabled = false;
    config.reload.enabled = false;
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
    let page = PageKey::from_name("notes");
    executor.document.get_or_create_page("notes".to_string());
    for index in 0..3 {
        let block = executor
            .document
            .create_block_with_text(&format!("page entry {index}"));
        executor.document.add_root_block_to_page(&page, block);
    }
    executor.view_mode = ViewMode::single_page(page);
    select_without_cursor(&mut executor);
    let mut runtime_state =
        AppRuntimeState::new(&config, config.visual.clone(), Path::new("/tmp"), &executor);
    runtime_state.viewport.set_scroll_offset(STALE_OFFSET);
    (config, link_index, executor, runtime_state)
}

#[test]
fn single_page_with_stale_offset_paints_rows_and_stores_clamped_offset() {
    let (config, link_index, mut executor, mut runtime_state) = scrolled_single_page();
    let mut terminal = Terminal::new(TestBackend::new(WIDTH, HEIGHT)).expect("terminal");

    draw(
        &mut terminal,
        &config,
        &link_index,
        &mut executor,
        &mut runtime_state,
        false,
    );

    let row_count = runtime_state.last_page_rows.len();
    assert!(row_count < HEIGHT as usize);
    assert_eq!(runtime_state.viewport.scroll_offset(), 0);
    let text = buffer_text(&terminal);
    assert!(text.contains("page entry 0"));
    assert!(text.contains("page entry 2"));
}

#[test]
fn prepared_rows_reuse_clamps_stale_offset() {
    let (config, link_index, mut executor, mut runtime_state) = scrolled_single_page();
    let mut terminal = Terminal::new(TestBackend::new(WIDTH, HEIGHT)).expect("terminal");
    draw(
        &mut terminal,
        &config,
        &link_index,
        &mut executor,
        &mut runtime_state,
        true,
    );
    assert_eq!(runtime_state.prepared_row_collection_count, 1);

    runtime_state.viewport.set_scroll_offset(STALE_OFFSET);
    draw(
        &mut terminal,
        &config,
        &link_index,
        &mut executor,
        &mut runtime_state,
        true,
    );

    assert_eq!(runtime_state.prepared_row_reuse_count, 1);
    assert_eq!(runtime_state.viewport.scroll_offset(), 0);
    assert!(buffer_text(&terminal).contains("page entry 2"));
}
