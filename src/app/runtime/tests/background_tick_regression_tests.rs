use std::cell::Cell;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime};

use crate::core::clipboard::{
    ClipboardBackend, ClipboardError, ClipboardImageData, clear_test_backend, set_test_backend,
};
use crate::core::commands::{Command, CommandExecutor, EditorMode};
use crate::core::config::AppConfig;
use crate::core::cursor::Cursor;
use crate::core::document::{FileSignature, LineEnding, PageKey, PageOrigin};
use crate::core::file_watcher::FileEvent;
use crate::core::git::{GitOperation, GitOperationError, GitStatus, GitWorker};
use crate::core::index::LinkIndex;
use crate::core::journal::format_journal_filename;
use crate::core::navigation_history::HistoryEntry;
use crate::core::persistence::{
    file_signature_from_path, load_document, page_file_path, save_page,
};
use crate::core::text::TextBuffer;
use crate::core::view_mode::ViewMode;
use crate::core::view_state::{PaneId, ViewState, ViewTarget};

use super::*;

struct ClipboardWriteTracker {
    text: Rc<RefCell<String>>,
    writes: Rc<Cell<usize>>,
}

impl ClipboardBackend for ClipboardWriteTracker {
    fn get_text(&mut self) -> Result<String, ClipboardError> {
        Ok(self.text.borrow().clone())
    }

    fn set_text(&mut self, text: &str) -> Result<(), ClipboardError> {
        self.writes.set(self.writes.get() + 1);
        *self.text.borrow_mut() = text.to_string();
        Ok(())
    }

    fn get_html(&mut self) -> Result<Option<String>, ClipboardError> {
        Ok(None)
    }

    fn get_image(&mut self) -> Result<Option<ClipboardImageData>, ClipboardError> {
        Ok(None)
    }
}

fn track_clipboard() -> (Rc<RefCell<String>>, Rc<Cell<usize>>) {
    let text = Rc::new(RefCell::new("preserve clipboard".to_string()));
    let writes = Rc::new(Cell::new(0));
    set_test_backend(Box::new(ClipboardWriteTracker {
        text: Rc::clone(&text),
        writes: Rc::clone(&writes),
    }));
    (text, writes)
}

fn setup_runtime() -> (
    tempfile::TempDir,
    AppConfig,
    CommandExecutor,
    AppRuntimeState,
    Rc<RefCell<LinkIndex>>,
    PageKey,
    crate::core::document::BlockId,
) {
    let temp_dir = tempfile::tempdir().unwrap();
    let mut config = AppConfig::load_from_path(Path::new(
        "/tmp/sinota-test-background-tick-nonexistent.toml",
    ));
    config.reload.enabled = false;

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);

    let page_key = executor
        .document
        .get_or_create_page("Alpha".to_string())
        .key
        .clone();
    let block_id = executor.document.create_block_with_text("hello");
    assert!(
        executor
            .document
            .add_root_block_to_page(&page_key, block_id)
    );

    let runtime_state =
        AppRuntimeState::new(&config, config.visual.clone(), temp_dir.path(), &executor);

    (
        temp_dir,
        config,
        executor,
        runtime_state,
        link_index,
        page_key,
        block_id,
    )
}

/// Task text of the reference pane's last painted cockpit rows, with all row
/// texts joined, so the assertions do not depend on the cockpit column layout
/// or on where task text wraps (spec 180 §3.4).
fn reference_cockpit_text(runtime: &AppRuntimeState) -> String {
    runtime
        .reference_pane_render
        .last_page_rows
        .iter()
        .filter_map(|row| match row {
            crate::ui::renderer::PageVisualRow::Content(content) => Some(content.text.as_ref()),
            _ => None,
        })
        .flat_map(str::split_whitespace)
        .collect::<Vec<_>>()
        .join(" ")
}

fn render_inactive_cockpit(
    terminal: &mut ratatui::Terminal<ratatui::backend::TestBackend>,
    config: &AppConfig,
    workspace: &Path,
    link_index: &Rc<RefCell<LinkIndex>>,
    executor: &mut CommandExecutor,
    runtime: &mut AppRuntimeState,
) -> String {
    use crate::core::view_state::PaneId;
    use crate::ui::inline_images::InlineImageRenderMachine;

    terminal
        .draw(|frame| {
            let pane = executor.pane_state.reference().unwrap().clone();
            runtime.with_pane_render_state(PaneId::Reference, |runtime| {
                executor.with_render_pane_state(&pane.target, &pane.state, |executor| {
                    let _ = crate::app::runtime::render_cycle::test_render_viewport_content(
                        frame,
                        ratatui::layout::Rect::new(51, 0, 49, 20),
                        crate::app::runtime::render_cycle::TestViewportRenderContext {
                            config,
                            workspace_dir: workspace,
                            current_wrap_width: 49,
                            allow_prepared_rows_reuse: true,
                            source_reveal_block: None,
                            inline_image_machine: &InlineImageRenderMachine::Disabled,
                            link_index,
                            executor,
                            runtime_state: runtime,
                        },
                    );
                });
            });
        })
        .unwrap();
    terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|cell| cell.symbol())
        .collect()
}

#[test]
fn external_reload_closes_code_chooser_after_source_change() {
    let (temp_dir, mut config, mut executor, mut runtime, link_index, page_key, block_id) =
        setup_runtime();
    executor.document.get_block_mut(&block_id).unwrap().text =
        TextBuffer::from_str("`first` and `second`");
    executor.document.mark_page_dirty(&page_key);
    save_page(&mut executor.document, &page_key, temp_dir.path(), &config).unwrap();
    executor.document.mark_page_clean(&page_key);
    runtime.code_copy_chooser =
        crate::ui::code_copy_chooser::CodeCopyChooserState::new(block_id, "`first` and `second`");
    let file_path = page_file_path(
        &page_key,
        "Alpha",
        temp_dir.path(),
        &config.persistence,
        false,
    )
    .unwrap();
    let (clipboard_text, clipboard_writes) = track_clipboard();
    std::thread::sleep(Duration::from_millis(10));
    std::fs::write(&file_path, "- externally changed\n").unwrap();
    runtime.pending_file_events.push_back(FileEvent::Modified(
        page_key.as_str().to_string(),
        file_path,
    ));
    process_background_tick(
        &mut config,
        temp_dir.path(),
        &mut executor,
        &mut runtime,
        &link_index,
        None,
    );
    assert!(runtime.code_copy_chooser.is_none());
    assert!(executor.status_alert().is_some_and(|alert| {
        alert.level == crate::core::commands::StatusAlertLevel::Warning
            && alert.message == "The source block changed or was deleted; nothing was copied."
    }));
    assert_eq!(
        executor.document.blocks_for_page(&page_key)[0].text_content(),
        "externally changed"
    );
    assert_eq!(clipboard_text.borrow().as_str(), "preserve clipboard");
    assert_eq!(clipboard_writes.get(), 0);
    clear_test_backend();
}

#[test]
fn unrelated_external_file_event_keeps_code_copy_chooser_open() {
    let (temp_dir, mut config, mut executor, mut runtime, link_index, _page_key, block_id) =
        setup_runtime();
    executor.document.get_block_mut(&block_id).unwrap().text =
        TextBuffer::from_str("`first` and `second`");
    runtime.code_copy_chooser =
        crate::ui::code_copy_chooser::CodeCopyChooserState::new(block_id, "`first` and `second`");
    runtime
        .pending_file_events
        .push_back(FileEvent::ThemeChanged(
            temp_dir.path().join("unrelated.toml"),
        ));
    let (clipboard_text, clipboard_writes) = track_clipboard();
    process_background_tick(
        &mut config,
        temp_dir.path(),
        &mut executor,
        &mut runtime,
        &link_index,
        None,
    );
    assert!(runtime.code_copy_chooser.is_some());
    assert!(executor.status_alert().is_none());
    assert_eq!(clipboard_text.borrow().as_str(), "preserve clipboard");
    assert_eq!(clipboard_writes.get(), 0);
    clear_test_backend();
}

#[test]
fn external_page_deletion_closes_code_chooser_after_confirmed_delete() {
    let (temp_dir, mut config, mut executor, mut runtime, link_index, page_key, block_id) =
        setup_runtime();
    executor.document.get_block_mut(&block_id).unwrap().text =
        TextBuffer::from_str("`first` and `second`");
    runtime.code_copy_chooser =
        crate::ui::code_copy_chooser::CodeCopyChooserState::new(block_id, "`first` and `second`");
    let (clipboard_text, clipboard_writes) = track_clipboard();
    // Only a page with a file can be deleted outside Sinota.
    save_page(&mut executor.document, &page_key, temp_dir.path(), &config).unwrap();
    std::fs::remove_file(
        page_file_path(
            &page_key,
            "Alpha",
            temp_dir.path(),
            &config.persistence,
            false,
        )
        .unwrap(),
    )
    .unwrap();
    let event = FileEvent::Deleted(page_key.as_str().to_string());
    runtime.pending_file_events.push_back(event.clone());
    for _ in 0..2 {
        process_background_tick(
            &mut config,
            temp_dir.path(),
            &mut executor,
            &mut runtime,
            &link_index,
            None,
        );
    }
    assert!(executor.document.get_block(&block_id).is_none());
    assert!(runtime.code_copy_chooser.is_none());
    assert!(executor.status_alert().is_some_and(|alert| {
        alert.level == crate::core::commands::StatusAlertLevel::Warning
            && alert.message == "The source block changed or was deleted; nothing was copied."
    }));
    assert_eq!(clipboard_text.borrow().as_str(), "preserve clipboard");
    assert_eq!(clipboard_writes.get(), 0);
    clear_test_backend();
}

#[test]
fn process_background_tick_reloads_clean_current_journal_after_startup_initialisation() {
    let workspace = tempfile::tempdir().unwrap();
    let mut config = AppConfig::default();
    config.reload.enabled = false;
    let journal_name = format_journal_filename(chrono::Local::now().date_naive());
    let page_key = PageKey::from_name(&journal_name);
    let journal_path = workspace
        .path()
        .join("journals")
        .join(format!("{journal_name}.md"));
    std::fs::create_dir_all(journal_path.parent().unwrap()).unwrap();
    std::fs::write(&journal_path, "- loaded current journal\n").unwrap();

    let document = load_document(workspace.path(), &config).unwrap();
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = crate::app::entry_helpers::create_executor_from_document(
        document,
        Rc::clone(&link_index),
        1000,
    );
    crate::app::bootstrap::initialize_startup_mode(&mut executor, workspace.path(), &config);
    assert!(!executor.document.get_page(&page_key).unwrap().dirty);
    let mut runtime_state =
        AppRuntimeState::new(&config, config.visual.clone(), workspace.path(), &executor);

    std::fs::write(&journal_path, "- externally changed journal\n").unwrap();
    runtime_state
        .pending_file_events
        .push_back(FileEvent::Modified(
            page_key.as_str().to_string(),
            journal_path,
        ));
    process_background_tick(
        &mut config,
        workspace.path(),
        &mut executor,
        &mut runtime_state,
        &link_index,
        None,
    );

    assert_eq!(
        executor.document.blocks_for_page(&page_key)[0].text_content(),
        "externally changed journal"
    );
    assert!(!executor.document.get_page(&page_key).unwrap().dirty);
}

#[test]
fn process_background_tick_reload_keeps_the_cursor_off_journal_frontmatter() {
    let workspace = tempfile::tempdir().unwrap();
    let mut config = AppConfig::default();
    config.reload.enabled = false;
    let journal_name = format_journal_filename(chrono::Local::now().date_naive());
    let page_key = PageKey::from_name(&journal_name);
    let journal_path = workspace
        .path()
        .join("journals")
        .join(format!("{journal_name}.md"));
    std::fs::create_dir_all(journal_path.parent().unwrap()).unwrap();
    std::fs::write(&journal_path, "list:: numbered\n\n- before\n").unwrap();

    let document = load_document(workspace.path(), &config).unwrap();
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = crate::app::entry_helpers::create_executor_from_document(
        document,
        Rc::clone(&link_index),
        1000,
    );
    let startup_block = executor.editor_mode().cursor().unwrap().block_id;
    assert_eq!(
        executor
            .document
            .get_block(&startup_block)
            .unwrap()
            .text_content(),
        "before"
    );
    let mut runtime_state =
        AppRuntimeState::new(&config, config.visual.clone(), workspace.path(), &executor);

    // Nothing matches the old cursor block, so the reload falls back.
    std::fs::write(&journal_path, "list:: numbered\n\n- entirely different\n").unwrap();
    runtime_state
        .pending_file_events
        .push_back(FileEvent::Modified(
            page_key.as_str().to_string(),
            journal_path,
        ));
    process_background_tick(
        &mut config,
        workspace.path(),
        &mut executor,
        &mut runtime_state,
        &link_index,
        None,
    );

    let cursor_block = executor.editor_mode().cursor().unwrap().block_id;
    assert_eq!(
        executor
            .document
            .get_block(&cursor_block)
            .unwrap()
            .text_content(),
        "entirely different"
    );
}

#[test]
fn process_background_tick_reload_in_an_excerpt_falls_back_to_its_root() {
    let workspace = tempfile::tempdir().unwrap();
    let mut config = AppConfig::default();
    config.reload.enabled = false;
    let journal_name = format_journal_filename(chrono::Local::now().date_naive());
    let page_key = PageKey::from_name(&journal_name);
    let journal_path = workspace
        .path()
        .join("journals")
        .join(format!("{journal_name}.md"));
    std::fs::create_dir_all(journal_path.parent().unwrap()).unwrap();
    let markdown = |child: &str| {
        format!(
            "list:: numbered\n\n- first\n- root\n  id:: 11111111-1111-4111-8111-111111111111\n  - {child}\n"
        )
    };
    std::fs::write(&journal_path, markdown("before")).unwrap();

    let document = load_document(workspace.path(), &config).unwrap();
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = crate::app::entry_helpers::create_executor_from_document(
        document,
        Rc::clone(&link_index),
        1000,
    );
    let root =
        crate::core::document::BlockId::from_str("11111111-1111-4111-8111-111111111111").unwrap();
    let child = executor.document.get_block(&root).unwrap().children[0];
    executor.view_mode = ViewMode::block_excerpt(page_key.clone(), root);
    executor.set_editor_mode(EditorMode::Edit {
        cursor: crate::core::cursor::Cursor::new(child, 0),
        char_selection: None,
    });
    let mut runtime_state =
        AppRuntimeState::new(&config, config.visual.clone(), workspace.path(), &executor);

    std::fs::write(&journal_path, markdown("entirely different")).unwrap();
    runtime_state
        .pending_file_events
        .push_back(FileEvent::Modified(
            page_key.as_str().to_string(),
            journal_path,
        ));
    process_background_tick(
        &mut config,
        workspace.path(),
        &mut executor,
        &mut runtime_state,
        &link_index,
        None,
    );

    assert!(executor.document.get_block(&child).is_none());
    assert_eq!(executor.editor_mode().cursor().unwrap().block_id, root);
}

#[test]
fn process_background_tick_reloads_theme_for_canonical_equivalent_event_path() {
    let temp_dir = tempfile::tempdir().unwrap();
    let nested_dir = temp_dir.path().join("nested");
    std::fs::create_dir(&nested_dir).unwrap();

    let theme_path = temp_dir.path().join("theme.toml");
    std::fs::write(&theme_path, "[visual]\nselection_bg = [4, 5, 6]\n").unwrap();
    let raw_theme_path = nested_dir.join("..").join("theme.toml");
    let canonical_theme_path = theme_path.canonicalize().unwrap();

    let mut config = AppConfig::default();
    config.reload.enabled = false;
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
    let mut runtime_state =
        AppRuntimeState::new(&config, config.visual.clone(), temp_dir.path(), &executor);
    runtime_state.active_theme_path = raw_theme_path;
    runtime_state
        .pending_file_events
        .push_back(FileEvent::ThemeChanged(canonical_theme_path));

    process_background_tick(
        &mut config,
        temp_dir.path(),
        &mut executor,
        &mut runtime_state,
        &link_index,
        None,
    );

    assert_eq!(
        config.visual.selection_bg,
        ratatui::style::Color::Rgb(4, 5, 6)
    );
    assert!(
        runtime_state
            .flash_message
            .as_deref()
            .is_some_and(|message| message.starts_with("[Theme Reloaded] "))
    );
}

#[test]
fn process_background_tick_suppresses_matching_pending_local_save_event() {
    let (temp_dir, config, mut executor, mut runtime_state, link_index, page_key, block_id) =
        setup_runtime();

    save_page(&mut executor.document, &page_key, temp_dir.path(), &config).unwrap();
    let file_path = page_file_path(
        &page_key,
        "Alpha",
        temp_dir.path(),
        &config.persistence,
        false,
    )
    .unwrap();

    std::thread::sleep(std::time::Duration::from_millis(10));
    std::fs::write(&file_path, "- saved by worker\n").unwrap();
    let pending_signature = file_signature_from_path(&file_path).unwrap();

    let dirty_generation = {
        let page = executor.document.get_page_mut(&page_key).unwrap();
        page.file_signature = Some(FileSignature {
            modified: SystemTime::UNIX_EPOCH,
            size_bytes: 0,
            content_hash: 0,
        });
        page.last_local_save_signature = None;
        page.dirty = false;
        page.dirty_generation
    };

    runtime_state.pending_local_saves.insert(
        page_key.clone(),
        crate::app::runtime::state::PendingLocalSave {
            dirty_generation,
            content_hash: pending_signature.content_hash,
            size_bytes: pending_signature.size_bytes,
        },
    );
    // PathBuf::new() is safe here: the page already exists in memory so the
    // tick handler resolves its file path via `page_file_path(...)` and never
    // reads the event's file path directly (that field is only used in the
    // `PageNotFound` / import branch).
    runtime_state
        .pending_file_events
        .push_back(FileEvent::Modified(
            page_key.as_str().to_string(),
            PathBuf::new(),
        ));

    let mut tick_config = config.clone();
    process_background_tick(
        &mut tick_config,
        temp_dir.path(),
        &mut executor,
        &mut runtime_state,
        &link_index,
        None,
    );

    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text_content(), "hello");
    assert_eq!(
        executor
            .document
            .get_page(&page_key)
            .unwrap()
            .file_signature,
        Some(FileSignature {
            modified: SystemTime::UNIX_EPOCH,
            size_bytes: 0,
            content_hash: 0,
        })
    );
}

#[test]
fn process_background_tick_keeps_dirty_page_unchanged_on_external_modify() {
    let (temp_dir, mut config, mut executor, mut runtime_state, link_index, page_key, block_id) =
        setup_runtime();

    save_page(&mut executor.document, &page_key, temp_dir.path(), &config).unwrap();
    let file_path = page_file_path(
        &page_key,
        "Alpha",
        temp_dir.path(),
        &config.persistence,
        false,
    )
    .unwrap();

    executor.document.get_block_mut(&block_id).unwrap().text = TextBuffer::from_str("local dirty");
    executor.document.mark_page_dirty(&page_key);

    std::thread::sleep(std::time::Duration::from_millis(10));
    std::fs::write(&file_path, "- disk changed\n").unwrap();
    // PathBuf::new() is safe here: the dirty check returns early before the
    // event_file_path is ever read (the import path is only reached when the
    // page is absent from memory, which is not the case in this test).
    runtime_state
        .pending_file_events
        .push_back(FileEvent::Modified(
            page_key.as_str().to_string(),
            PathBuf::new(),
        ));

    process_background_tick(
        &mut config,
        temp_dir.path(),
        &mut executor,
        &mut runtime_state,
        &link_index,
        None,
    );

    let page = executor.document.get_page(&page_key).unwrap();
    let block = executor.document.get_block(&block_id).unwrap();
    assert!(
        page.dirty,
        "dirty in-memory state must win over disk changes"
    );
    assert_eq!(block.text_content(), "local dirty");
}

#[test]
fn process_background_tick_reprojects_open_tasks_overview_after_external_task_reload() {
    let (temp_dir, mut config, mut executor, mut runtime, link_index, page_key, block_id) =
        setup_runtime();
    executor.document.get_block_mut(&block_id).unwrap().text =
        TextBuffer::from_str("TODO external task\ndue:: 2027-01-02\npriority:: low");
    executor.document.mark_page_dirty(&page_key);
    save_page(&mut executor.document, &page_key, temp_dir.path(), &config).unwrap();
    executor.document.mark_page_clean(&page_key);
    assert!(executor.execute(Command::OpenTasksOverview).success);
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(block_id),
        multi_block_selection: None,
        table_row_selection: None,
    });
    assert!(
        executor
            .execute(Command::OpenTaskSourceFromSelection)
            .success
    );
    assert_eq!(executor.view_mode, ViewMode::single_page(page_key.clone()));
    assert!(executor.execute(Command::NavigateBack).success);
    assert!(matches!(executor.view_mode, ViewMode::TasksOverview { .. }));
    assert_eq!(executor.selected_block(), Some(block_id));
    assert!(
        executor
            .execute(Command::OpenCurrentTargetInReferencePane)
            .success
    );
    use crate::app::runtime::state::{PreparedRowsInputs, PreparedRowsKey};
    runtime.prepared_rows_key = Some(PreparedRowsKey::from_inputs(PreparedRowsInputs {
        view_target: executor.current_view_target(),
        view_mode: executor.view_mode.clone(),
        editor_mode: executor.editor_mode().clone(),
        stream_cursor_context: executor.stream_cursor_context().clone(),
        single_page_cursor_context: executor.single_page_cursor_context(),
        property_browse_row_position: None,
        namespace_tag_row_position: None,
        page_search: &runtime.page_search,
        viewport_area: runtime.last_viewport_area,
        source_reveal_block: None,
        source_reveal_applied: false,
        inline_image_machine: crate::ui::inline_images::InlineImageMachineKind::Disabled,
        inline_image_cell_size: None,
        inline_image_dimensions: &runtime.inline_image_dimension_cache,
    }));
    let reference = executor.pane_state.reference().unwrap();
    runtime.reference_pane_render.prepared_rows_key =
        Some(PreparedRowsKey::from_inputs(PreparedRowsInputs {
            view_target: reference.target.clone(),
            view_mode: executor.view_mode.clone(),
            editor_mode: executor.editor_mode().clone(),
            stream_cursor_context: executor.stream_cursor_context().clone(),
            single_page_cursor_context: executor.single_page_cursor_context(),
            property_browse_row_position: None,
            namespace_tag_row_position: None,
            page_search: &runtime.reference_pane_render.page_search,
            viewport_area: runtime.reference_pane_render.last_viewport_area,
            source_reveal_block: None,
            source_reveal_applied: false,
            inline_image_machine: crate::ui::inline_images::InlineImageMachineKind::Disabled,
            inline_image_cell_size: None,
            inline_image_dimensions: &runtime.inline_image_dimension_cache,
        }));
    assert!(runtime.prepared_rows_key.is_some());
    assert!(runtime.reference_pane_render.prepared_rows_key.is_some());
    let file_path = page_file_path(
        &page_key,
        "Alpha",
        temp_dir.path(),
        &config.persistence,
        false,
    )
    .unwrap();
    assert!(runtime.prepared_rows_key.is_some());
    assert!(runtime.reference_pane_render.prepared_rows_key.is_some());
    std::thread::sleep(Duration::from_millis(10));
    std::fs::write(
        &file_path,
        "- TODO external task\ndue:: 2027-01-03\npriority:: high\n",
    )
    .unwrap();
    runtime.pending_file_events.push_back(FileEvent::Modified(
        page_key.as_str().to_string(),
        file_path,
    ));
    process_background_tick(
        &mut config,
        temp_dir.path(),
        &mut executor,
        &mut runtime,
        &link_index,
        None,
    );
    let projection = executor.collect_tasks_overview_projection();
    let reloaded_task = executor
        .document
        .blocks_for_page(&page_key)
        .into_iter()
        .find(|block| block.text_content().starts_with("TODO external task"))
        .expect("reloaded task source");
    assert!(
        projection
            .iter()
            .any(|row| row.source_block_id() == Some(reloaded_task.id))
    );
    assert_eq!(executor.selected_block(), Some(reloaded_task.id));
    assert_eq!(
        reloaded_task.text_content(),
        "TODO external task\ndue:: 2027-01-03\npriority:: high"
    );
    assert!(runtime.prepared_rows_key.is_none());
    assert!(runtime.primary_pane_render.prepared_rows_key.is_none());
}

#[test]
fn external_reload_remaps_removed_cockpit_task_to_task_and_preserves_unrelated_selection() {
    let (temp_dir, mut config, mut executor, mut runtime, link_index, alpha_page, alpha_root) =
        setup_runtime();
    executor.document.get_block_mut(&alpha_root).unwrap().text =
        TextBuffer::from_str("ordinary heading");
    let alpha_task = executor
        .document
        .create_block_with_text("TODO selected task");
    executor
        .document
        .add_root_block_to_page(&alpha_page, alpha_task);
    executor.document.mark_page_dirty(&alpha_page);
    save_page(
        &mut executor.document,
        &alpha_page,
        temp_dir.path(),
        &config,
    )
    .unwrap();
    executor.document.mark_page_clean(&alpha_page);

    let beta_page = executor
        .document
        .get_or_create_page("Beta".into())
        .key
        .clone();
    let beta_task = executor
        .document
        .create_block_with_text("TODO unrelated task");
    executor
        .document
        .add_root_block_to_page(&beta_page, beta_task);
    executor.document.mark_page_dirty(&beta_page);
    save_page(&mut executor.document, &beta_page, temp_dir.path(), &config).unwrap();
    executor.document.mark_page_clean(&beta_page);

    assert!(executor.execute(Command::OpenTasksOverview).success);
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(alpha_task),
        multi_block_selection: None,
        table_row_selection: None,
    });
    let alpha_path = page_file_path(
        &alpha_page,
        "Alpha",
        temp_dir.path(),
        &config.persistence,
        false,
    )
    .unwrap();
    std::thread::sleep(Duration::from_millis(10));
    std::fs::write(&alpha_path, "- ordinary heading\n").unwrap();
    runtime.pending_file_events.push_back(FileEvent::Modified(
        alpha_page.as_str().into(),
        alpha_path.clone(),
    ));
    process_background_tick(
        &mut config,
        temp_dir.path(),
        &mut executor,
        &mut runtime,
        &link_index,
        None,
    );

    assert_eq!(executor.selected_block(), Some(beta_task));
    assert_ne!(executor.selected_block(), Some(alpha_root));
    let rows = executor.collect_tasks_overview_projection();
    assert!(
        rows.iter()
            .any(|row| row.source_block_id() == Some(beta_task))
    );
    assert!(
        !rows
            .iter()
            .any(|row| row.source_block_id() == Some(alpha_task))
    );

    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(beta_task),
        multi_block_selection: None,
        table_row_selection: None,
    });
    std::thread::sleep(Duration::from_millis(10));
    std::fs::write(&alpha_path, "- revised ordinary heading\n").unwrap();
    runtime
        .pending_file_events
        .push_back(FileEvent::Modified(alpha_page.as_str().into(), alpha_path));
    process_background_tick(
        &mut config,
        temp_dir.path(),
        &mut executor,
        &mut runtime,
        &link_index,
        None,
    );
    assert_eq!(executor.selected_block(), Some(beta_task));
}

#[test]
fn process_background_tick_preserves_dirty_task_in_conflict_copy_on_external_modify() {
    let (temp_dir, mut config, mut executor, mut runtime, link_index, page_key, block_id) =
        setup_runtime();
    executor.document.get_block_mut(&block_id).unwrap().text =
        TextBuffer::from_str("TODO original\ndue:: 2027-01-02\npriority:: low");
    executor.document.mark_page_dirty(&page_key);
    save_page(&mut executor.document, &page_key, temp_dir.path(), &config).unwrap();
    executor.document.mark_page_clean(&page_key);
    let disk_path = page_file_path(
        &page_key,
        "Alpha",
        temp_dir.path(),
        &config.persistence,
        false,
    )
    .unwrap();
    assert!(executor.execute(Command::OpenTasksOverview).success);
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(block_id),
        multi_block_selection: None,
        table_row_selection: None,
    });
    let local_text = "DOING local edit\ndue:: 2027-01-03\npriority:: high";
    executor.document.get_block_mut(&block_id).unwrap().text = TextBuffer::from_str(local_text);
    executor.document.mark_page_dirty(&page_key);
    std::thread::sleep(Duration::from_millis(10));
    let disk_text = "- TODO conflicting disk\ndue:: 2027-01-04\npriority:: normal\n";
    std::fs::write(&disk_path, disk_text).unwrap();
    runtime.pending_file_events.push_back(FileEvent::Modified(
        page_key.as_str().to_string(),
        disk_path.clone(),
    ));
    process_background_tick(
        &mut config,
        temp_dir.path(),
        &mut executor,
        &mut runtime,
        &link_index,
        None,
    );
    // Both versions survive: the disk version is loaded into the page and the
    // local task lives on in the conflict copy (spec/96-file-reload.md 4.3).
    assert!(!executor.document.get_page(&page_key).unwrap().dirty);
    assert_eq!(std::fs::read_to_string(&disk_path).unwrap(), disk_text);
    let copy_text = std::fs::read_dir(temp_dir.path().join(&config.persistence.pages_directory))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| path.to_string_lossy().contains("(conflict "))
        .map(|path| std::fs::read_to_string(path).unwrap())
        .expect("conflict copy written");
    assert!(copy_text.contains("DOING local edit"));
    assert!(copy_text.contains("due:: 2027-01-03"));
    let projection = executor.collect_tasks_overview_projection();
    assert!(
        projection
            .iter()
            .any(|row| row.status() == Some(crate::core::format::TaskStatus::Doing)),
        "the copy's local task is projected"
    );
}

#[test]
fn unrelated_page_reload_preserves_cockpit_selection() {
    let (temp_dir, mut config, mut executor, mut runtime, link_index, alpha_page, alpha_block) =
        setup_runtime();
    executor.document.get_block_mut(&alpha_block).unwrap().text =
        TextBuffer::from_str("TODO selected Alpha");
    executor.document.mark_page_dirty(&alpha_page);
    save_page(
        &mut executor.document,
        &alpha_page,
        temp_dir.path(),
        &config,
    )
    .unwrap();
    executor.document.mark_page_clean(&alpha_page);
    let beta_page = executor
        .document
        .get_or_create_page("Beta".into())
        .key
        .clone();
    let beta_block = executor.document.create_block_with_text("TODO Beta source");
    executor
        .document
        .add_root_block_to_page(&beta_page, beta_block);
    executor.document.mark_page_dirty(&beta_page);
    save_page(&mut executor.document, &beta_page, temp_dir.path(), &config).unwrap();
    executor.document.mark_page_clean(&beta_page);
    assert!(executor.execute(Command::OpenTasksOverview).success);
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(alpha_block),
        multi_block_selection: None,
        table_row_selection: None,
    });
    let path = page_file_path(
        &beta_page,
        "Beta",
        temp_dir.path(),
        &config.persistence,
        false,
    )
    .unwrap();
    std::thread::sleep(Duration::from_millis(10));
    std::fs::write(&path, "- TODO Beta updated externally\n").unwrap();
    runtime
        .pending_file_events
        .push_back(FileEvent::Modified(beta_page.as_str().into(), path));
    process_background_tick(
        &mut config,
        temp_dir.path(),
        &mut executor,
        &mut runtime,
        &link_index,
        None,
    );
    assert_eq!(executor.selected_block(), Some(alpha_block));
    let projection = executor.collect_tasks_overview_projection();
    assert!(
        projection
            .iter()
            .any(|row| row.source_block_id() == Some(alpha_block))
    );
    assert!(projection.iter().any(|row| {
        row.status() == Some(crate::core::format::TaskStatus::Todo)
            && row
                .source_block_id()
                .is_some_and(|id| id != alpha_block && id != beta_block)
    }));
}

#[test]
fn task_dialog_enter_rejects_external_reload_snapshot_without_mutation() {
    use crate::app::runtime::input_dispatch::dialogs::{
        dispatch_task_due_dialog_key_event, dispatch_task_priority_dialog_key_event,
    };
    use crate::ui::input::{NormalizedKey, NormalizedKeyCode};

    for priority_dialog in [false, true] {
        let (temp_dir, mut config, mut executor, mut runtime, link_index, page_key, block_id) =
            setup_runtime();
        let original = "TODO dialog task\ndue:: 2027-01-02\npriority:: normal";
        executor.document.get_block_mut(&block_id).unwrap().text = TextBuffer::from_str(original);
        executor.document.mark_page_dirty(&page_key);
        save_page(&mut executor.document, &page_key, temp_dir.path(), &config).unwrap();
        executor.document.mark_page_clean(&page_key);
        assert!(executor.execute(Command::OpenTasksOverview).success);
        executor.set_editor_mode(EditorMode::Select {
            selected_block: Some(block_id),
            multi_block_selection: None,
            table_row_selection: None,
        });
        if priority_dialog {
            runtime.task_priority_dialog =
                Some(crate::ui::task_priority_dialog::TaskPriorityDialogState {
                    source_page: page_key.clone(),
                    source_block: block_id,
                    original_text: original.into(),
                    task_label: "TODO dialog task".into(),
                    original_priority: crate::core::format::TaskPriority::Normal,
                    selected_index: 0,
                });
        } else {
            runtime.task_due_dialog = Some(crate::ui::task_due_dialog::TaskDueDialogState {
                source_page: page_key.clone(),
                source_block: block_id,
                original_text: original.into(),
                task_label: "TODO dialog task".into(),
                input: "2027-01-03".into(),
                cursor: 10,
                linked: false,
                has_due: true,
                remove_focused: false,
            });
        }
        let path = page_file_path(
            &page_key,
            "Alpha",
            temp_dir.path(),
            &config.persistence,
            false,
        )
        .unwrap();
        std::thread::sleep(Duration::from_millis(10));
        std::fs::write(
            &path,
            "- TODO reloaded task\ndue:: 2027-01-04\npriority:: low\n",
        )
        .unwrap();
        runtime
            .pending_file_events
            .push_back(FileEvent::Modified(page_key.as_str().into(), path));
        process_background_tick(
            &mut config,
            temp_dir.path(),
            &mut executor,
            &mut runtime,
            &link_index,
            None,
        );
        let undo_before = executor.undo_stack_len();
        let key = NormalizedKey::bare(NormalizedKeyCode::Enter);
        if priority_dialog {
            assert!(dispatch_task_priority_dialog_key_event(
                &key,
                &mut executor,
                &mut runtime
            ));
        } else {
            assert!(dispatch_task_due_dialog_key_event(
                &key,
                &mut executor,
                &mut runtime
            ));
        }
        assert_eq!(executor.undo_stack_len(), undo_before);
        assert!(!executor.document.get_page(&page_key).unwrap().dirty);
        let current = executor
            .document
            .blocks_for_page(&page_key)
            .into_iter()
            .find(|block| block.text_content().starts_with("TODO reloaded task"))
            .expect("reloaded source");
        assert!(current.text_content().contains("priority:: low"));
        assert!(
            runtime
                .flash_message
                .as_deref()
                .is_some_and(|message| !message.is_empty())
        );
    }
}

#[test]
fn process_background_tick_suppresses_deleted_event_when_file_still_exists() {
    // Reproduces the Windows atomic-save regression: fs::rename replacing an existing
    // .md file generates a spurious Remove event before the Create event. The page
    // must NOT be destroyed when the file is still present on disk.
    let (temp_dir, mut config, mut executor, mut runtime_state, link_index, page_key, block_id) =
        setup_runtime();

    save_page(&mut executor.document, &page_key, temp_dir.path(), &config).unwrap();

    // Simulate the spurious Remove event from an atomic rename — file still on disk.
    runtime_state
        .pending_file_events
        .push_back(FileEvent::Deleted(page_key.as_str().to_string()));

    process_background_tick(
        &mut config,
        temp_dir.path(),
        &mut executor,
        &mut runtime_state,
        &link_index,
        None,
    );

    assert!(
        executor.document.get_page(&page_key).is_some(),
        "page must survive a spurious Deleted event when file still exists on disk"
    );
    assert!(
        executor.document.get_block(&block_id).is_some(),
        "blocks must survive a spurious Deleted event when file still exists on disk"
    );
}

#[test]
fn process_background_tick_suppresses_deleted_event_when_pending_own_save_registered() {
    // Reproduces the race-window variant: file event arrives before the save
    // worker has sent its completion (pending_local_saves still populated).
    let (temp_dir, mut config, mut executor, mut runtime_state, link_index, page_key, block_id) =
        setup_runtime();

    // Register a pending own-save for this page (mimics start_autosave_request).
    runtime_state.pending_local_saves.insert(
        page_key.clone(),
        crate::app::runtime::state::PendingLocalSave {
            dirty_generation: 0,
            content_hash: 0,
            size_bytes: 0,
        },
    );

    // File genuinely absent from disk so the file-exists check cannot save us.
    runtime_state
        .pending_file_events
        .push_back(FileEvent::Deleted(page_key.as_str().to_string()));

    process_background_tick(
        &mut config,
        temp_dir.path(),
        &mut executor,
        &mut runtime_state,
        &link_index,
        None,
    );

    assert!(
        executor.document.get_page(&page_key).is_some(),
        "page must survive a Deleted event while an own-save is in flight"
    );
    assert!(
        executor.document.get_block(&block_id).is_some(),
        "blocks must survive a Deleted event while an own-save is in flight"
    );
}

#[test]
fn process_background_tick_imports_externally_created_page_file() {
    // When an external tool creates a new .md file while Sinota is running, a
    // Modified event is emitted for a page key that is not yet in memory.
    // The tick handler must import the page into the document without restart.
    let temp_dir = tempfile::tempdir().unwrap();
    let mut config = AppConfig::load_from_path(Path::new(
        "/tmp/sinota-test-background-tick-import-nonexistent.toml",
    ));
    config.reload.enabled = false;

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
    let mut runtime_state =
        AppRuntimeState::new(&config, config.visual.clone(), temp_dir.path(), &executor);
    let mut executor = executor;

    // Create the pages directory and write a new .md file externally
    let pages_dir = temp_dir.path().join(&config.persistence.pages_directory);
    std::fs::create_dir_all(&pages_dir).unwrap();
    let file_path = pages_dir.join("AI Page.md");
    std::fs::write(&file_path, "- Hello from the AI agent\n- Second block\n").unwrap();

    // Emit a Modified event carrying the new page key and file path
    let new_page_key = PageKey::from_name("AI Page");
    runtime_state
        .pending_file_events
        .push_back(FileEvent::Modified(
            new_page_key.as_str().to_string(),
            file_path.clone(),
        ));

    // Verify the page is not in memory before the tick
    assert!(
        executor.document.get_page(&new_page_key).is_none(),
        "page must not be in memory before the tick"
    );

    process_background_tick(
        &mut config,
        temp_dir.path(),
        &mut executor,
        &mut runtime_state,
        &link_index,
        None,
    );

    // The page must now be in memory with its blocks
    let imported_page = executor
        .document
        .get_page(&new_page_key)
        .expect("externally created page must be imported by the background tick");
    assert_eq!(imported_page.display_name, "AI Page");

    let blocks = executor.document.blocks_for_page(&new_page_key);
    assert_eq!(
        blocks.len(),
        2,
        "both blocks from the file must be imported"
    );
    assert!(
        blocks
            .iter()
            .any(|b| b.text_content() == "Hello from the AI agent"),
        "first block content must be imported"
    );
    assert!(
        blocks.iter().any(|b| b.text_content() == "Second block"),
        "second block content must be imported"
    );
}

#[test]
fn imported_task_invalidates_inactive_cockpit_rows_and_renders_on_next_paint() {
    use crate::core::commands::EditorMode;
    use crate::core::view_state::{PaneId, PaneViewState, ViewState, ViewTarget};
    use crate::ui::inline_images::InlineImageRenderMachine;

    let temp_dir = tempfile::tempdir().unwrap();
    let mut config = AppConfig::default();
    config.reload.enabled = false;
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
    executor.pane_state.set_reference(PaneViewState::new(
        ViewTarget::TasksOverview,
        ViewState::new(
            EditorMode::Select {
                selected_block: None,
                multi_block_selection: None,
                table_row_selection: None,
            },
            0,
            None,
        ),
    ));
    let active_mode = executor.editor_mode().clone();
    let active_view = executor.view_mode.clone();
    let mut runtime =
        AppRuntimeState::new(&config, config.visual.clone(), temp_dir.path(), &executor);
    runtime.workspace_ready = true;
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 20)).unwrap();
    let render_config = config.clone();
    let draw_inactive = |terminal: &mut ratatui::Terminal<ratatui::backend::TestBackend>,
                         executor: &mut CommandExecutor,
                         runtime: &mut AppRuntimeState| {
        terminal
            .draw(|frame| {
                let pane = executor.pane_state.reference().unwrap().clone();
                runtime.with_pane_render_state(PaneId::Reference, |runtime| {
                    executor.with_render_pane_state(&pane.target, &pane.state, |executor| {
                        let _ = crate::app::runtime::render_cycle::test_render_viewport_content(
                            frame,
                            ratatui::layout::Rect::new(51, 0, 49, 20),
                            crate::app::runtime::render_cycle::TestViewportRenderContext {
                                config: &render_config,
                                workspace_dir: temp_dir.path(),
                                current_wrap_width: 49,
                                allow_prepared_rows_reuse: true,
                                source_reveal_block: None,
                                inline_image_machine: &InlineImageRenderMachine::Disabled,
                                link_index: &link_index,
                                executor,
                                runtime_state: runtime,
                            },
                        );
                    });
                });
            })
            .unwrap();
        terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|cell| cell.symbol())
            .collect::<String>()
    };
    let before = draw_inactive(&mut terminal, &mut executor, &mut runtime);
    assert!(runtime.reference_pane_render.prepared_rows_key.is_some());
    assert!(!before.contains("imported"));
    assert!(!reference_cockpit_text(&runtime).contains("imported cockpit row"));
    let undo_before = executor.undo_stack_len();
    let dirty_before = executor
        .document
        .pages()
        .map(|page| (page.key.clone(), page.dirty))
        .collect::<Vec<_>>();
    let pages_dir = temp_dir.path().join(&config.persistence.pages_directory);
    std::fs::create_dir_all(&pages_dir).unwrap();
    let path = pages_dir.join("Imported task.md");
    std::fs::write(&path, "- TODO imported cockpit row\n").unwrap();
    let key = PageKey::from_name("Imported task");
    runtime
        .pending_file_events
        .push_back(FileEvent::Modified(key.as_str().into(), path));
    process_background_tick(
        &mut config,
        temp_dir.path(),
        &mut executor,
        &mut runtime,
        &link_index,
        None,
    );
    assert!(runtime.reference_pane_render.prepared_rows_key.is_none());
    assert!(runtime.prepared_rows_key.is_none());
    assert_eq!(executor.editor_mode(), active_mode);
    assert_eq!(executor.view_mode, active_view);
    let after = draw_inactive(&mut terminal, &mut executor, &mut runtime);
    assert!(runtime.reference_pane_render.prepared_rows_key.is_some());
    assert!(after.contains("imported"));
    assert!(reference_cockpit_text(&runtime).contains("imported cockpit row"));
    assert!(executor.document.pages().all(|page| {
        dirty_before
            .iter()
            .find(|(key, _)| key == &page.key)
            .map(|(_, dirty)| *dirty)
            .unwrap_or(false)
            == page.dirty
    }));
    assert_eq!(executor.undo_stack_len(), undo_before);
    let after = draw_inactive(&mut terminal, &mut executor, &mut runtime);
    assert!(after.contains("imported"));
    assert!(reference_cockpit_text(&runtime).contains("imported cockpit row"));
    assert_eq!(executor.undo_stack_len(), undo_before);
}

#[test]
fn skipped_external_import_reuses_inactive_cockpit_prepared_rows() {
    use crate::core::commands::EditorMode;
    use crate::core::view_state::{PaneViewState, ViewState, ViewTarget};

    let temp_dir = tempfile::tempdir().unwrap();
    let mut config = AppConfig::default();
    config.reload.enabled = false;
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
    executor.pane_state.set_reference(PaneViewState::new(
        ViewTarget::TasksOverview,
        ViewState::new(
            EditorMode::Select {
                selected_block: None,
                multi_block_selection: None,
                table_row_selection: None,
            },
            0,
            None,
        ),
    ));
    let mut runtime =
        AppRuntimeState::new(&config, config.visual.clone(), temp_dir.path(), &executor);
    runtime.workspace_ready = true;
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 20)).unwrap();
    render_inactive_cockpit(
        &mut terminal,
        &config,
        temp_dir.path(),
        &link_index,
        &mut executor,
        &mut runtime,
    );
    let cached_rows = Rc::clone(&runtime.reference_pane_render.last_page_rows);
    let cache_key = runtime
        .reference_pane_render
        .prepared_rows_key
        .clone()
        .unwrap();
    let undo_before = executor.undo_stack_len();
    let dirty_before = executor
        .document
        .pages()
        .map(|page| (page.key.clone(), page.dirty))
        .collect::<Vec<_>>();
    let pages_dir = temp_dir.path().join(&config.persistence.pages_directory);
    std::fs::create_dir_all(&pages_dir).unwrap();
    let path = pages_dir.join("Empty external page.md");
    let key = PageKey::from_name("Missing external page");
    runtime
        .pending_file_events
        .push_back(FileEvent::Modified(key.as_str().into(), path));
    process_background_tick(
        &mut config,
        temp_dir.path(),
        &mut executor,
        &mut runtime,
        &link_index,
        None,
    );
    assert!(executor.document.get_page(&key).is_none());
    assert!(runtime.reference_pane_render.prepared_rows_key.as_ref() == Some(&cache_key));
    assert!(Rc::ptr_eq(
        &cached_rows,
        &runtime.reference_pane_render.last_page_rows
    ));
    render_inactive_cockpit(
        &mut terminal,
        &config,
        temp_dir.path(),
        &link_index,
        &mut executor,
        &mut runtime,
    );
    assert!(Rc::ptr_eq(
        &cached_rows,
        &runtime.reference_pane_render.last_page_rows
    ));
    assert_eq!(executor.undo_stack_len(), undo_before);
    for page in executor.document.pages() {
        assert_eq!(
            dirty_before
                .iter()
                .find(|(key, _)| key == &page.key)
                .unwrap()
                .1,
            page.dirty
        );
    }
}

#[test]
fn process_background_tick_imports_externally_created_mounted_page_file_with_mounted_origin() {
    let temp_dir = tempfile::tempdir().unwrap();
    let mut config = AppConfig::load_from_path(Path::new(
        "/tmp/sinota-test-background-tick-mount-import-nonexistent.toml",
    ));
    config.reload.enabled = false;

    let mount_dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(temp_dir.path().join(".sinota")).unwrap();
    std::fs::write(
        temp_dir.path().join(".sinota/mounts.toml"),
        format!(
            "[mounts.kb]\npath = {}\n",
            crate::core::mounts::path_to_toml_string_for_tests(mount_dir.path())
        ),
    )
    .unwrap();

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
    let mut runtime_state =
        AppRuntimeState::new(&config, config.visual.clone(), temp_dir.path(), &executor);
    let mut executor = executor;
    use crate::core::commands::EditorMode;
    use crate::core::view_state::{PaneViewState, ViewState, ViewTarget};
    executor.pane_state.set_reference(PaneViewState::new(
        ViewTarget::TasksOverview,
        ViewState::new(
            EditorMode::Select {
                selected_block: None,
                multi_block_selection: None,
                table_row_selection: None,
            },
            0,
            None,
        ),
    ));
    runtime_state.workspace_ready = true;
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 20)).unwrap();
    render_inactive_cockpit(
        &mut terminal,
        &config,
        temp_dir.path(),
        &link_index,
        &mut executor,
        &mut runtime_state,
    );
    assert!(
        runtime_state
            .reference_pane_render
            .prepared_rows_key
            .is_some()
    );
    let undo_before = executor.undo_stack_len();

    // A completely empty mount would count as disconnected.
    std::fs::write(mount_dir.path().join("other.txt"), "stays\n").unwrap();
    let file_path = mount_dir.path().join("Mounted AI Page.md");
    std::fs::write(&file_path, "- TODO mounted task\n").unwrap();
    let file_path = std::fs::canonicalize(file_path).unwrap();
    let new_page_key = PageKey::from_name("Mounted AI Page");
    runtime_state
        .pending_file_events
        .push_back(FileEvent::Modified(
            new_page_key.as_str().to_string(),
            file_path.clone(),
        ));

    process_background_tick(
        &mut config,
        temp_dir.path(),
        &mut executor,
        &mut runtime_state,
        &link_index,
        None,
    );

    let page = executor
        .document
        .get_page(&new_page_key)
        .expect("mounted page should be imported");
    assert!(matches!(
        &page.origin,
        PageOrigin::Mounted { mount_alias, relative_path }
            if mount_alias == "kb"
                && relative_path == &std::path::PathBuf::from("Mounted AI Page.md")
    ));
    assert!(
        runtime_state
            .reference_pane_render
            .prepared_rows_key
            .is_none()
    );
    let mounted_render = render_inactive_cockpit(
        &mut terminal,
        &config,
        temp_dir.path(),
        &link_index,
        &mut executor,
        &mut runtime_state,
    );
    assert!(mounted_render.contains("mounted"));
    assert!(reference_cockpit_text(&runtime_state).contains("mounted task"));
    assert_eq!(executor.undo_stack_len(), undo_before);

    assert!(executor.execute(Command::OpenTasksOverview).success);
    let mounted_task = executor
        .document
        .blocks_for_page(&new_page_key)
        .into_iter()
        .find(|block| block.text_content() == "TODO mounted task")
        .expect("mounted task source")
        .id;
    assert!(
        executor
            .collect_tasks_overview_projection()
            .iter()
            .any(|row| row.source_block_id() == Some(mounted_task))
    );

    std::fs::remove_file(&file_path).unwrap();
    runtime_state
        .pending_file_events
        .push_back(FileEvent::Deleted(new_page_key.as_str().to_string()));
    process_background_tick(
        &mut config,
        temp_dir.path(),
        &mut executor,
        &mut runtime_state,
        &link_index,
        None,
    );
    process_background_tick(
        &mut config,
        temp_dir.path(),
        &mut executor,
        &mut runtime_state,
        &link_index,
        None,
    );
    assert!(executor.document.get_page(&new_page_key).is_none());
    assert!(
        !executor
            .collect_tasks_overview_projection()
            .iter()
            .any(|row| row.source_block_id() == Some(mounted_task))
    );
}

#[test]
fn process_background_tick_rejects_import_when_alias_collides() {
    let temp_dir = tempfile::tempdir().unwrap();
    let mut config = AppConfig::load_from_path(Path::new(
        "/tmp/sinota-test-background-tick-duplicate-import-nonexistent.toml",
    ));
    config.reload.enabled = false;

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
    let existing_key = executor
        .document
        .get_or_create_page("Existing".to_string())
        .key
        .clone();
    executor
        .document
        .add_property_block(&existing_key, "alias:: shared");
    let mut runtime_state =
        AppRuntimeState::new(&config, config.visual.clone(), temp_dir.path(), &executor);

    let pages_dir = temp_dir.path().join(&config.persistence.pages_directory);
    std::fs::create_dir_all(&pages_dir).unwrap();
    let file_path = pages_dir.join("Imported.md");
    std::fs::write(&file_path, "alias:: shared\n- duplicate alias\n").unwrap();
    let imported_key = PageKey::from_name("Imported");
    runtime_state
        .pending_file_events
        .push_back(FileEvent::Modified(
            imported_key.as_str().to_string(),
            file_path,
        ));

    process_background_tick(
        &mut config,
        temp_dir.path(),
        &mut executor,
        &mut runtime_state,
        &link_index,
        None,
    );

    assert!(
        executor.document.get_page(&imported_key).is_none(),
        "duplicate alias import must be rejected"
    );
}

/// Delete the block on "Alpha", then let the tick import a new page file which
/// holds its ID. Returns the undo steps before and after the tick.
fn undo_steps_across_import_of_a_deleted_block(imported_text: &str) -> (usize, usize) {
    let (temp_dir, mut config, mut executor, mut runtime_state, link_index, page_key, block_id) =
        setup_runtime();
    executor
        .document
        .add_property_block(&page_key, "alias:: shared");
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(block_id),
        multi_block_selection: None,
        table_row_selection: None,
    });
    assert!(executor.execute(Command::DeleteSelectionSubtree).success);
    let before = executor.undo_stack_len();

    let pages_dir = temp_dir.path().join(&config.persistence.pages_directory);
    std::fs::create_dir_all(&pages_dir).unwrap();
    let file_path = pages_dir.join("Imported.md");
    std::fs::write(&file_path, format!("{imported_text}  id:: {block_id}\n")).unwrap();
    runtime_state
        .pending_file_events
        .push_back(FileEvent::Modified(
            PageKey::from_name("Imported").as_str().to_string(),
            file_path,
        ));

    process_background_tick(
        &mut config,
        temp_dir.path(),
        &mut executor,
        &mut runtime_state,
        &link_index,
        None,
    );

    (before, executor.undo_stack_len())
}

#[test]
fn process_background_tick_import_removes_the_undo_steps_of_the_imported_page() {
    assert_eq!(
        undo_steps_across_import_of_a_deleted_block("- moved\n"),
        (1, 0)
    );
}

#[test]
fn process_background_tick_rejected_import_keeps_the_undo_steps() {
    assert_eq!(
        undo_steps_across_import_of_a_deleted_block("alias:: shared\n- moved\n"),
        (1, 1)
    );
}

#[test]
fn process_background_tick_mounted_same_key_different_path_routes_import_and_does_not_reload_open_page()
 {
    let temp_dir = tempfile::tempdir().unwrap();
    let mut config = AppConfig::default();
    config.reload.enabled = false;

    let mount_dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(temp_dir.path().join(".sinota")).unwrap();
    std::fs::write(
        temp_dir.path().join(".sinota/mounts.toml"),
        format!(
            "[mounts.kb]\npath = {}\n",
            crate::core::mounts::path_to_toml_string_for_tests(mount_dir.path())
        ),
    )
    .unwrap();

    let collision_path = mount_dir.path().join("other/Collide.md");
    std::fs::create_dir_all(collision_path.parent().unwrap()).unwrap();
    std::fs::write(&collision_path, "- collision content\n").unwrap();
    let collision_path = std::fs::canonicalize(collision_path).unwrap();

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
    let key = PageKey::from_name("Collide");
    let mut page = crate::core::document::Page::new_mounted(
        "Collide".to_string(),
        "kb".to_string(),
        PathBuf::from("orig/Collide.md"),
    );
    page.key = key.clone();
    executor.document.insert_page(page);
    let block_id = executor.document.create_block_with_text("loaded content");
    executor.document.add_root_block_to_page(&key, block_id);

    let mut runtime_state =
        AppRuntimeState::new(&config, config.visual.clone(), temp_dir.path(), &executor);
    runtime_state
        .pending_file_events
        .push_back(FileEvent::Modified(
            key.as_str().to_string(),
            collision_path,
        ));

    process_background_tick(
        &mut config,
        temp_dir.path(),
        &mut executor,
        &mut runtime_state,
        &link_index,
        None,
    );

    let block = executor.document.get_block(&block_id).unwrap();
    assert_eq!(block.text_content(), "loaded content");
    assert!(runtime_state.flash_message.is_none());
}

#[test]
fn process_background_tick_mounted_move_updates_relative_path_without_flash() {
    let temp_dir = tempfile::tempdir().unwrap();
    let mut config = AppConfig::default();
    config.reload.enabled = false;

    let mount_dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(temp_dir.path().join(".sinota")).unwrap();
    std::fs::write(
        temp_dir.path().join(".sinota/mounts.toml"),
        format!(
            "[mounts.kb]\npath = {}\n",
            crate::core::mounts::path_to_toml_string_for_tests(mount_dir.path())
        ),
    )
    .unwrap();

    let moved_path = mount_dir.path().join("moved/Move Me.md");
    std::fs::create_dir_all(moved_path.parent().unwrap()).unwrap();
    std::fs::write(&moved_path, "- moved content\n").unwrap();
    let moved_path = std::fs::canonicalize(moved_path).unwrap();

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
    let key = PageKey::from_name("Move Me");
    let mut page = crate::core::document::Page::new_mounted(
        "Move Me".to_string(),
        "kb".to_string(),
        PathBuf::from("old/Move Me.md"),
    );
    page.key = key.clone();
    // A saved page whose file was moved unchanged: there is no conflict, so the
    // dirty page keeps its content while only the mounted path metadata moves.
    page.file_signature = file_signature_from_path(&moved_path);
    executor.document.insert_page(page);

    let mut runtime_state =
        AppRuntimeState::new(&config, config.visual.clone(), temp_dir.path(), &executor);
    runtime_state
        .pending_file_events
        .push_back(FileEvent::Modified(key.as_str().to_string(), moved_path));

    process_background_tick(
        &mut config,
        temp_dir.path(),
        &mut executor,
        &mut runtime_state,
        &link_index,
        None,
    );

    let page = executor.document.get_page(&key).unwrap();
    assert!(matches!(
        &page.origin,
        PageOrigin::Mounted { relative_path, .. }
            if relative_path == &PathBuf::from("moved/Move Me.md")
    ));
    assert!(runtime_state.flash_message.is_none());
}

#[test]
fn process_background_tick_mounted_ambiguous_multi_event_order_converges_without_flash_spam() {
    let temp_dir = tempfile::tempdir().unwrap();
    let mut config = AppConfig::default();
    config.reload.enabled = false;

    let mount_dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(temp_dir.path().join(".sinota")).unwrap();
    std::fs::write(
        temp_dir.path().join(".sinota/mounts.toml"),
        format!(
            "[mounts.kb]\npath = {}\n",
            crate::core::mounts::path_to_toml_string_for_tests(mount_dir.path())
        ),
    )
    .unwrap();

    let moved_path = mount_dir.path().join("new/Converge.md");
    std::fs::create_dir_all(moved_path.parent().unwrap()).unwrap();
    std::fs::write(&moved_path, "- moved then modified\n").unwrap();
    let moved_path = std::fs::canonicalize(moved_path).unwrap();

    let collision_path = mount_dir.path().join("other/Converge.md");
    std::fs::create_dir_all(collision_path.parent().unwrap()).unwrap();
    std::fs::write(&collision_path, "- collision file\n").unwrap();
    let collision_path = std::fs::canonicalize(collision_path).unwrap();

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
    let key = PageKey::from_name("Converge");
    let mut page = crate::core::document::Page::new_mounted(
        "Converge".to_string(),
        "kb".to_string(),
        PathBuf::from("old/Converge.md"),
    );
    page.key = key.clone();
    // A saved page whose file was moved unchanged: there is no conflict, so the
    // dirty page keeps its content while only the mounted path metadata moves.
    page.file_signature = file_signature_from_path(&moved_path);
    executor.document.insert_page(page);
    let block_id = executor.document.create_block_with_text("old content");
    executor.document.add_root_block_to_page(&key, block_id);

    let mut runtime_state =
        AppRuntimeState::new(&config, config.visual.clone(), temp_dir.path(), &executor);
    runtime_state
        .pending_file_events
        .push_back(FileEvent::Modified(
            key.as_str().to_string(),
            moved_path.clone(),
        ));
    runtime_state
        .pending_file_events
        .push_back(FileEvent::Modified(
            key.as_str().to_string(),
            collision_path,
        ));

    process_background_tick(
        &mut config,
        temp_dir.path(),
        &mut executor,
        &mut runtime_state,
        &link_index,
        None,
    );

    let page = executor.document.get_page(&key).unwrap();
    let block = executor.document.get_block(&block_id).unwrap();
    assert!(matches!(
        &page.origin,
        PageOrigin::Mounted { relative_path, .. }
            if relative_path == Path::new("new/Converge.md")
    ));
    assert_eq!(block.text_content(), "old content");
    assert!(runtime_state.flash_message.is_none());
}

/// The page continues with the file reported first, although the other one is
/// the moved file. The unsaved edits must survive in a conflict copy.
#[test]
fn process_background_tick_mounted_other_file_reported_before_the_moved_one_keeps_all_versions() {
    let temp_dir = tempfile::tempdir().unwrap();
    let mut config = AppConfig::default();
    config.reload.enabled = false;

    let mount_dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(temp_dir.path().join(".sinota")).unwrap();
    std::fs::write(
        temp_dir.path().join(".sinota/mounts.toml"),
        format!(
            "[mounts.kb]\npath = {}\n",
            crate::core::mounts::path_to_toml_string_for_tests(mount_dir.path())
        ),
    )
    .unwrap();

    let moved_path = mount_dir.path().join("new/Converge.md");
    std::fs::create_dir_all(moved_path.parent().unwrap()).unwrap();
    std::fs::write(&moved_path, "- moved then modified\n").unwrap();
    let moved_path = std::fs::canonicalize(moved_path).unwrap();

    let collision_path = mount_dir.path().join("other/Converge.md");
    std::fs::create_dir_all(collision_path.parent().unwrap()).unwrap();
    std::fs::write(&collision_path, "- collision file\n").unwrap();
    let collision_path = std::fs::canonicalize(collision_path).unwrap();

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::new(Rc::clone(&link_index), 1000);
    let key = PageKey::from_name("Converge");
    let mut page = crate::core::document::Page::new_mounted(
        "Converge".to_string(),
        "kb".to_string(),
        PathBuf::from("old/Converge.md"),
    );
    page.key = key.clone();
    // A saved page whose file was moved unchanged.
    page.file_signature = file_signature_from_path(&moved_path);
    page.line_ending = LineEnding::Lf;
    executor.document.insert_page(page);
    let block_id = executor.document.create_block_with_text("old content");
    executor.document.add_root_block_to_page(&key, block_id);

    let mut runtime_state =
        AppRuntimeState::new(&config, config.visual.clone(), temp_dir.path(), &executor);
    runtime_state
        .pending_file_events
        .push_back(FileEvent::Modified(
            key.as_str().to_string(),
            collision_path.clone(),
        ));
    runtime_state
        .pending_file_events
        .push_back(FileEvent::Modified(
            key.as_str().to_string(),
            moved_path.clone(),
        ));

    process_background_tick(
        &mut config,
        temp_dir.path(),
        &mut executor,
        &mut runtime_state,
        &link_index,
        None,
    );

    let page = executor.document.get_page(&key).unwrap();
    assert!(matches!(
        &page.origin,
        PageOrigin::Mounted { relative_path, .. }
            if relative_path == Path::new("other/Converge.md")
    ));
    let first = executor.document.get_block(&page.root_blocks[0]).unwrap();
    assert_eq!(first.text_content(), "collision file");
    assert_eq!(
        std::fs::read_to_string(&collision_path).unwrap(),
        "- collision file\n"
    );
    assert_eq!(
        std::fs::read_to_string(&moved_path).unwrap(),
        "- moved then modified\n"
    );
    let copies: Vec<_> = std::fs::read_dir(collision_path.parent().unwrap())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.to_string_lossy().contains("(conflict "))
        .collect();
    assert_eq!(copies.len(), 1);
    assert_eq!(
        std::fs::read_to_string(&copies[0]).unwrap(),
        "- old content\n"
    );
}

#[test]
fn process_background_tick_retries_transient_invalid_data_until_file_recovers() {
    let (temp_dir, mut config, mut executor, mut runtime_state, link_index, page_key, block_id) =
        setup_runtime();

    save_page(&mut executor.document, &page_key, temp_dir.path(), &config).unwrap();
    executor.document.mark_page_clean(&page_key);
    let file_path = page_file_path(
        &page_key,
        "Alpha",
        temp_dir.path(),
        &config.persistence,
        false,
    )
    .unwrap();

    std::fs::write(&file_path, [0xffu8, 0xfeu8]).unwrap();

    runtime_state
        .pending_file_events
        .push_back(FileEvent::Modified(
            page_key.as_str().to_string(),
            file_path.clone(),
        ));

    process_background_tick(
        &mut config,
        temp_dir.path(),
        &mut executor,
        &mut runtime_state,
        &link_index,
        None,
    );

    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        "hello"
    );
    assert!(runtime_state.retry_manager.retry_count(&page_key) >= 1);

    std::thread::sleep(std::time::Duration::from_secs(2));
    std::fs::write(&file_path, "- recovered\n").unwrap();

    process_background_tick(
        &mut config,
        temp_dir.path(),
        &mut executor,
        &mut runtime_state,
        &link_index,
        None,
    );

    let blocks = executor.document.blocks_for_page(&page_key);
    assert_eq!(blocks.len(), 1, "recovered page should have one root block");
    assert_eq!(blocks[0].text_content(), "recovered");
    assert_eq!(runtime_state.retry_manager.retry_count(&page_key), 0);
}

#[test]
fn process_background_tick_confirms_real_delete_on_second_observation() {
    let (temp_dir, mut config, mut executor, mut runtime_state, link_index, page_key, block_id) =
        setup_runtime();
    assert!(
        executor
            .execute(Command::OpenPageByName {
                query: "Alpha".to_string(),
            })
            .success
    );
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(block_id, 0),
        char_selection: None,
    });

    save_page(&mut executor.document, &page_key, temp_dir.path(), &config).unwrap();
    let file_path = page_file_path(
        &page_key,
        "Alpha",
        temp_dir.path(),
        &config.persistence,
        false,
    )
    .unwrap();
    std::fs::remove_file(file_path).unwrap();

    runtime_state
        .pending_file_events
        .push_back(FileEvent::Deleted(page_key.as_str().to_string()));
    process_background_tick(
        &mut config,
        temp_dir.path(),
        &mut executor,
        &mut runtime_state,
        &link_index,
        None,
    );

    assert!(
        executor.document.get_page(&page_key).is_some(),
        "first missing-file observation should defer deletion"
    );
    assert!(executor.document.get_block(&block_id).is_some());

    process_background_tick(
        &mut config,
        temp_dir.path(),
        &mut executor,
        &mut runtime_state,
        &link_index,
        None,
    );

    assert!(
        executor.document.get_page(&page_key).is_none(),
        "second missing-file observation should confirm real deletion"
    );
    assert!(executor.document.get_block(&block_id).is_none());
}

#[test]
fn process_background_tick_deletes_selected_cockpit_source_and_remaps_to_eligible_task() {
    let (temp_dir, mut config, mut executor, mut runtime, link_index, alpha_page, alpha_block) =
        setup_runtime();
    executor.document.get_block_mut(&alpha_block).unwrap().text =
        TextBuffer::from_str("TODO Alpha task");
    executor.document.mark_page_dirty(&alpha_page);
    save_page(
        &mut executor.document,
        &alpha_page,
        temp_dir.path(),
        &config,
    )
    .unwrap();
    executor.document.mark_page_clean(&alpha_page);
    let beta_page = executor
        .document
        .get_or_create_page("Beta".into())
        .key
        .clone();
    let beta_block = executor.document.create_block_with_text("TODO Beta task");
    executor
        .document
        .add_root_block_to_page(&beta_page, beta_block);
    executor.document.mark_page_dirty(&beta_page);
    save_page(&mut executor.document, &beta_page, temp_dir.path(), &config).unwrap();
    executor.document.mark_page_clean(&beta_page);
    assert!(executor.execute(Command::OpenTasksOverview).success);
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(alpha_block),
        multi_block_selection: None,
        table_row_selection: None,
    });
    use crate::app::runtime::state::{PreparedRowsInputs, PreparedRowsKey};
    runtime.prepared_rows_key = Some(PreparedRowsKey::from_inputs(PreparedRowsInputs {
        view_target: executor.current_view_target(),
        view_mode: executor.view_mode.clone(),
        editor_mode: executor.editor_mode().clone(),
        stream_cursor_context: executor.stream_cursor_context().clone(),
        single_page_cursor_context: executor.single_page_cursor_context(),
        property_browse_row_position: None,
        namespace_tag_row_position: None,
        page_search: &runtime.page_search,
        viewport_area: runtime.last_viewport_area,
        source_reveal_block: None,
        source_reveal_applied: false,
        inline_image_machine: crate::ui::inline_images::InlineImageMachineKind::Disabled,
        inline_image_cell_size: None,
        inline_image_dimensions: &runtime.inline_image_dimension_cache,
    }));
    assert!(runtime.prepared_rows_key.is_some());
    let alpha_path = page_file_path(
        &alpha_page,
        "Alpha",
        temp_dir.path(),
        &config.persistence,
        false,
    )
    .unwrap();
    std::fs::remove_file(&alpha_path).unwrap();
    runtime
        .pending_file_events
        .push_back(FileEvent::Deleted(alpha_page.as_str().into()));
    let undo_before = executor.undo_stack_len();
    process_background_tick(
        &mut config,
        temp_dir.path(),
        &mut executor,
        &mut runtime,
        &link_index,
        None,
    );
    assert!(executor.document.get_page(&alpha_page).is_some());
    assert_eq!(executor.selected_block(), Some(alpha_block));
    process_background_tick(
        &mut config,
        temp_dir.path(),
        &mut executor,
        &mut runtime,
        &link_index,
        None,
    );
    assert!(executor.document.get_page(&alpha_page).is_none());
    assert!(executor.document.get_block(&alpha_block).is_none());
    assert_eq!(
        executor
            .document
            .get_block(&beta_block)
            .unwrap()
            .text_content(),
        "TODO Beta task"
    );
    let projection = executor.collect_tasks_overview_projection();
    assert!(
        !projection
            .iter()
            .any(|row| row.source_block_id() == Some(alpha_block))
    );
    assert!(
        projection
            .iter()
            .any(|row| row.source_block_id() == Some(beta_block))
    );
    assert_eq!(executor.selected_block(), Some(beta_block));
    assert_eq!(executor.undo_stack_len(), undo_before);
    assert!(runtime.prepared_rows_key.is_none());
}

#[test]
fn stale_task_dialog_confirmations_after_watcher_deletion_are_rejected() {
    use crate::app::runtime::input_dispatch::commands::{
        CommandDispatchOutcome, dispatch_key_action,
    };
    use crate::app::runtime::input_dispatch::dialogs::{
        dispatch_task_due_dialog_key_event, dispatch_task_priority_dialog_key_event,
    };
    use crate::app::runtime::input_dispatch::{
        RootInputEvent, TaskDialogRootEventOwnership, preprocess_task_dialog_root_event,
    };
    use crate::ui::input::{NormalizedKey, NormalizedKeyCode};
    use crate::ui::tui::KeyAction;

    for priority_dialog in [false, true] {
        let (temp_dir, mut config, mut executor, mut runtime, link_index, page_key, alpha_block) =
            setup_runtime();
        executor.document.get_block_mut(&alpha_block).unwrap().text =
            TextBuffer::from_str("TODO Alpha task\ndue:: 2027-01-02\npriority:: normal");
        executor.document.mark_page_dirty(&page_key);
        save_page(&mut executor.document, &page_key, temp_dir.path(), &config).unwrap();
        executor.document.mark_page_clean(&page_key);
        let beta_page = executor
            .document
            .get_or_create_page("Beta".into())
            .key
            .clone();
        let beta_block = executor.document.create_block_with_text("TODO Beta task");
        executor
            .document
            .add_root_block_to_page(&beta_page, beta_block);
        executor.document.mark_page_dirty(&beta_page);
        save_page(&mut executor.document, &beta_page, temp_dir.path(), &config).unwrap();
        executor.document.mark_page_clean(&beta_page);
        assert!(executor.execute(Command::OpenTasksOverview).success);
        executor.set_editor_mode(EditorMode::Select {
            selected_block: Some(alpha_block),
            multi_block_selection: None,
            table_row_selection: None,
        });

        let mut keymap = crate::ui::tui::Keymap::arrow_first();
        let mut quick_open = crate::ui::quick_open::QuickOpenState::new(20);
        let mut command_list = crate::ui::command_list::CommandListState::new();
        let mut workspace_switcher = crate::ui::workspace_switcher::WorkspaceSwitcherState::new();
        let mut rename = crate::ui::page_lifecycle_dialog::RenamePageDialogState::new();
        let mut delete = crate::ui::page_lifecycle_dialog::DeletePageDialogState::new();
        let mut move_page = crate::ui::page_lifecycle_dialog::MovePageToWorkspaceDialogState::new();
        let mut should_render = false;
        let outcome = dispatch_key_action(
            KeyAction::Command(if priority_dialog {
                Command::OpenTaskPriorityDialog
            } else {
                Command::OpenTaskDueDialog
            }),
            &mut keymap,
            &mut executor,
            &mut runtime,
            &mut quick_open,
            &mut command_list,
            &mut workspace_switcher,
            &mut rename,
            &mut delete,
            &mut move_page,
            &[],
            temp_dir.path(),
            &config,
            None,
            80,
            &mut should_render,
        );
        assert!(matches!(outcome, CommandDispatchOutcome::Handled));
        assert!(should_render);
        assert!(if priority_dialog {
            runtime.task_priority_dialog.is_some()
        } else {
            runtime.task_due_dialog.is_some()
        });

        let alpha_path = page_file_path(
            &page_key,
            "Alpha",
            temp_dir.path(),
            &config.persistence,
            false,
        )
        .unwrap();
        std::fs::remove_file(&alpha_path).unwrap();
        runtime
            .pending_file_events
            .push_back(FileEvent::Deleted(page_key.as_str().into()));
        process_background_tick(
            &mut config,
            temp_dir.path(),
            &mut executor,
            &mut runtime,
            &link_index,
            None,
        );
        assert!(executor.document.get_page(&page_key).is_some());
        process_background_tick(
            &mut config,
            temp_dir.path(),
            &mut executor,
            &mut runtime,
            &link_index,
            None,
        );
        assert!(executor.document.get_page(&page_key).is_none());
        let undo_before_confirm = executor.undo_stack_len();
        let enter = NormalizedKey::bare(NormalizedKeyCode::Enter);
        let mut pending_alt_escape = None;
        let ownership = preprocess_task_dialog_root_event(
            &RootInputEvent::KeyPress(crossterm::event::KeyEvent::new(
                crossterm::event::KeyCode::Enter,
                crossterm::event::KeyModifiers::NONE,
            )),
            &mut runtime,
            &mut keymap,
            &mut pending_alt_escape,
        );
        assert_eq!(ownership, TaskDialogRootEventOwnership::Key);
        if priority_dialog {
            assert!(dispatch_task_priority_dialog_key_event(
                &enter,
                &mut executor,
                &mut runtime
            ));
            assert_eq!(
                runtime.flash_message.as_deref(),
                Some(rust_i18n::t!("dialogs.task_priority.stale").as_ref())
            );
        } else {
            assert!(dispatch_task_due_dialog_key_event(
                &enter,
                &mut executor,
                &mut runtime
            ));
            assert_eq!(
                runtime.flash_message.as_deref(),
                Some(rust_i18n::t!("dialogs.task_due.stale").as_ref())
            );
        }
        assert_eq!(executor.undo_stack_len(), undo_before_confirm);
        assert_eq!(
            executor
                .document
                .get_block(&beta_block)
                .unwrap()
                .text_content(),
            "TODO Beta task"
        );
        assert!(
            !executor
                .collect_tasks_overview_projection()
                .iter()
                .any(|row| row.source_block_id() == Some(alpha_block))
        );
    }
}

#[test]
fn cockpit_source_deletion_reconciles_inactive_reference_target_and_history() {
    let (temp_dir, mut config, mut executor, mut runtime, link_index, alpha_page, alpha_block) =
        setup_runtime();
    executor.document.get_block_mut(&alpha_block).unwrap().text =
        TextBuffer::from_str("TODO Alpha task");
    executor.document.mark_page_dirty(&alpha_page);
    save_page(
        &mut executor.document,
        &alpha_page,
        temp_dir.path(),
        &config,
    )
    .unwrap();
    executor.document.mark_page_clean(&alpha_page);
    let beta_page = executor
        .document
        .get_or_create_page("Beta".into())
        .key
        .clone();
    let beta_block = executor.document.create_block_with_text("TODO Beta task");
    executor
        .document
        .add_root_block_to_page(&beta_page, beta_block);
    executor.document.mark_page_dirty(&beta_page);
    save_page(&mut executor.document, &beta_page, temp_dir.path(), &config).unwrap();
    executor.document.mark_page_clean(&beta_page);
    assert!(executor.execute(Command::OpenTasksOverview).success);
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(alpha_block),
        multi_block_selection: None,
        table_row_selection: None,
    });
    assert!(
        executor
            .execute(Command::OpenInReferencePane {
                target: crate::core::view_state::ViewTarget::SinglePage(alpha_page.clone()),
            })
            .success
    );
    runtime.reference_pane_visible = true;
    let mut reference = executor.pane_state.reference().unwrap().clone();
    reference.navigation_history.push(HistoryEntry::new(
        crate::core::view_state::ViewTarget::SinglePage(alpha_page.clone()),
        reference.state.clone(),
    ));
    assert!(executor.pane_state.set_pane(PaneId::Reference, reference));
    assert_eq!(executor.pane_state.active_pane(), PaneId::Primary);
    use crate::app::runtime::state::{PreparedRowsInputs, PreparedRowsKey};
    runtime.prepared_rows_key = Some(PreparedRowsKey::from_inputs(PreparedRowsInputs {
        view_target: executor.current_view_target(),
        view_mode: executor.view_mode.clone(),
        editor_mode: executor.editor_mode().clone(),
        stream_cursor_context: executor.stream_cursor_context().clone(),
        single_page_cursor_context: executor.single_page_cursor_context(),
        property_browse_row_position: None,
        namespace_tag_row_position: None,
        page_search: &runtime.page_search,
        viewport_area: runtime.last_viewport_area,
        source_reveal_block: None,
        source_reveal_applied: false,
        inline_image_machine: crate::ui::inline_images::InlineImageMachineKind::Disabled,
        inline_image_cell_size: None,
        inline_image_dimensions: &runtime.inline_image_dimension_cache,
    }));
    let reference = executor.pane_state.reference().unwrap();
    runtime.reference_pane_render.prepared_rows_key =
        Some(PreparedRowsKey::from_inputs(PreparedRowsInputs {
            view_target: reference.target.clone(),
            view_mode: executor.view_mode.clone(),
            editor_mode: executor.editor_mode().clone(),
            stream_cursor_context: executor.stream_cursor_context().clone(),
            single_page_cursor_context: executor.single_page_cursor_context(),
            property_browse_row_position: None,
            namespace_tag_row_position: None,
            page_search: &runtime.reference_pane_render.page_search,
            viewport_area: runtime.reference_pane_render.last_viewport_area,
            source_reveal_block: None,
            source_reveal_applied: false,
            inline_image_machine: crate::ui::inline_images::InlineImageMachineKind::Disabled,
            inline_image_cell_size: None,
            inline_image_dimensions: &runtime.inline_image_dimension_cache,
        }));
    assert!(runtime.prepared_rows_key.is_some());
    assert!(runtime.reference_pane_render.prepared_rows_key.is_some());
    let fallback = executor.current_view_target();
    assert_eq!(fallback, crate::core::view_state::ViewTarget::TasksOverview);

    let alpha_path = page_file_path(
        &alpha_page,
        "Alpha",
        temp_dir.path(),
        &config.persistence,
        false,
    )
    .unwrap();
    std::fs::remove_file(&alpha_path).unwrap();
    runtime
        .pending_file_events
        .push_back(FileEvent::Deleted(alpha_page.as_str().into()));
    process_background_tick(
        &mut config,
        temp_dir.path(),
        &mut executor,
        &mut runtime,
        &link_index,
        None,
    );
    process_background_tick(
        &mut config,
        temp_dir.path(),
        &mut executor,
        &mut runtime,
        &link_index,
        None,
    );

    assert!(executor.document.get_page(&alpha_page).is_none());
    assert_eq!(
        executor.view_mode,
        ViewMode::TasksOverview {
            page_title: config.tasks.page_title.clone()
        }
    );
    let rows = executor.collect_tasks_overview_projection();
    assert!(
        !rows
            .iter()
            .any(|row| row.source_block_id() == Some(alpha_block))
    );
    assert!(
        rows.iter()
            .any(|row| row.source_block_id() == Some(beta_block))
    );
    assert_eq!(executor.selected_block(), Some(beta_block));
    let reference = executor.pane_state.reference().unwrap();
    assert_eq!(reference.target, fallback);
    assert!(
        !reference
            .navigation_history
            .contains_single_page_target(&alpha_page)
    );
    assert!(
        !executor
            .navigation_history
            .contains_single_page_target(&alpha_page)
    );
    assert!(
        executor
            .view_state_store
            .get(&crate::core::view_state::ViewTarget::SinglePage(alpha_page))
            .is_none()
    );
    assert!(runtime.reference_pane_render.prepared_rows_key.is_none());
    assert!(runtime.prepared_rows_key.is_none());
}

#[test]
fn watcher_delete_with_cursorless_active_split_view_uses_fallback_and_preserves_reference_state() {
    let (temp_dir, mut config, mut executor, mut runtime_state, link_index, alpha_key, alpha_block) =
        setup_runtime();
    executor.document.get_block_mut(&alpha_block).unwrap().text =
        TextBuffer::from_str("remove needle");
    let beta_key = executor
        .document
        .get_or_create_page("Beta".to_string())
        .key
        .clone();
    let beta_block = executor.document.create_block_with_text("keep needle");
    assert!(
        executor
            .document
            .add_root_block_to_page(&beta_key, beta_block)
    );
    assert!(
        executor
            .execute(Command::OpenPageByName {
                query: "Alpha".to_string()
            })
            .success
    );
    assert!(
        executor
            .execute(Command::OpenInReferencePane {
                target: crate::core::view_state::ViewTarget::SinglePage(beta_key.clone()),
            })
            .success
    );

    let mut primary = executor.pane_state.primary().clone();
    primary.state.editor_mode = EditorMode::Select {
        selected_block: None,
        multi_block_selection: None,
        table_row_selection: None,
    };
    primary.state.scroll_top = 17;
    primary.state.source_reveal_block = Some(alpha_block);
    primary.navigation_history.push(HistoryEntry::new(
        crate::core::view_state::ViewTarget::SinglePage(alpha_key.clone()),
        primary.state.clone(),
    ));
    assert!(executor.pane_state.set_pane(PaneId::Primary, primary));
    executor.set_editor_mode(EditorMode::Select {
        selected_block: None,
        multi_block_selection: None,
        table_row_selection: None,
    });
    executor.save_current_view_state(17);
    assert!(
        executor
            .view_state_store
            .get(&crate::core::view_state::ViewTarget::SinglePage(
                alpha_key.clone()
            ))
            .is_some()
    );
    let mut reference = executor.pane_state.reference().unwrap().clone();
    reference.state.scroll_top = 29;
    reference.state.source_reveal_block = Some(beta_block);
    reference.navigation_history.push(HistoryEntry::new(
        crate::core::view_state::ViewTarget::SinglePage(beta_key.clone()),
        reference.state.clone(),
    ));
    assert!(executor.pane_state.set_pane(PaneId::Reference, reference));

    assert!(runtime_state.page_search.open(&mut executor));
    assert!(runtime_state.page_search.insert_char('n', &mut executor));
    runtime_state.with_pane_render_state(PaneId::Reference, |runtime_state| {
        let reference = executor.pane_state.reference().unwrap().clone();
        executor.with_render_pane_state(&reference.target, &reference.state, |executor| {
            assert!(runtime_state.page_search.open(executor));
            assert!(runtime_state.page_search.insert_char('n', executor));
        });
    });

    save_page(&mut executor.document, &alpha_key, temp_dir.path(), &config).unwrap();
    executor.document.mark_page_clean(&alpha_key);
    std::fs::remove_file(
        page_file_path(
            &alpha_key,
            "Alpha",
            temp_dir.path(),
            &config.persistence,
            false,
        )
        .unwrap(),
    )
    .unwrap();
    runtime_state
        .pending_file_events
        .push_back(FileEvent::Deleted(alpha_key.as_str().to_string()));
    process_background_tick(
        &mut config,
        temp_dir.path(),
        &mut executor,
        &mut runtime_state,
        &link_index,
        None,
    );
    process_background_tick(
        &mut config,
        temp_dir.path(),
        &mut executor,
        &mut runtime_state,
        &link_index,
        None,
    );

    assert!(executor.document.get_page(&alpha_key).is_none());
    let fallback = executor.current_view_target();
    assert_ne!(fallback, ViewTarget::SinglePage(alpha_key.clone()));
    match (&fallback, &executor.view_mode) {
        (ViewTarget::SinglePage(target), ViewMode::SinglePage(view_mode_target)) => {
            assert_eq!(target, view_mode_target);
        }
        _ => panic!("watcher fallback target and live view mode must agree"),
    }
    assert_eq!(
        executor
            .pane_state
            .pane(executor.pane_state.active_pane())
            .unwrap()
            .target,
        fallback
    );
    let primary = executor.pane_state.primary();
    assert_eq!(primary.target, fallback);
    assert_eq!(primary.state.scroll_top, 0);
    assert_eq!(primary.state.source_reveal_block, None);
    assert!(
        !primary
            .navigation_history
            .contains_single_page_target(&alpha_key)
    );
    assert!(
        !executor
            .navigation_history
            .contains_single_page_target(&alpha_key)
    );
    assert!(
        executor
            .view_state_store
            .get(&crate::core::view_state::ViewTarget::SinglePage(
                alpha_key.clone()
            ))
            .is_none()
    );
    assert_eq!(runtime_state.page_search.match_count(), 0);
    let reference = executor.pane_state.reference().unwrap();
    assert_eq!(
        reference.target,
        crate::core::view_state::ViewTarget::SinglePage(beta_key)
    );
    assert_eq!(reference.state.scroll_top, 29);
    assert_eq!(reference.state.source_reveal_block, Some(beta_block));
    assert!(reference.navigation_history.can_go_back());
    assert!(
        !reference
            .navigation_history
            .contains_single_page_target(&alpha_key)
    );
    assert_eq!(
        runtime_state
            .reference_pane_render
            .page_search
            .match_count(),
        1
    );

    let reopen = executor.execute(Command::OpenPageByName {
        query: "Alpha".to_string(),
    });
    assert!(reopen.success);
    assert_eq!(reopen.restored_scroll_top, None);
    let recreated_block = executor.document.get_page(&alpha_key).unwrap().root_blocks[0];
    assert_eq!(
        executor.editor_mode(),
        EditorMode::Edit {
            cursor: Cursor::new(recreated_block, 0),
            char_selection: None,
        }
    );
    let primary = executor.pane_state.primary();
    assert_eq!(
        primary.target,
        crate::core::view_state::ViewTarget::SinglePage(alpha_key)
    );
    assert_eq!(primary.state.scroll_top, 0);
    assert_eq!(primary.state.source_reveal_block, None);
    let reference = executor.pane_state.reference().unwrap();
    assert_eq!(reference.state.scroll_top, 29);
    assert_eq!(reference.state.source_reveal_block, Some(beta_block));
}

#[test]
fn process_background_tick_applies_external_reload_even_when_git_worker_updates_in_same_tick() {
    let (temp_dir, mut config, mut executor, mut runtime_state, link_index, page_key, _block_id) =
        setup_runtime();

    save_page(&mut executor.document, &page_key, temp_dir.path(), &config).unwrap();
    executor.document.mark_page_clean(&page_key);
    let file_path = page_file_path(
        &page_key,
        "Alpha",
        temp_dir.path(),
        &config.persistence,
        false,
    )
    .unwrap();
    std::fs::write(&file_path, "- pulled content\n").unwrap();

    runtime_state
        .pending_file_events
        .push_back(FileEvent::Modified(
            page_key.as_str().to_string(),
            file_path,
        ));

    let git_worker = GitWorker::new(temp_dir.path().to_path_buf(), 600)
        .expect("git worker should start for status-channel test");
    git_worker.send_operation_error(GitOperationError::failed(
        GitOperation::Pull,
        "local".to_string(),
        "simulated git update".to_string(),
    ));

    let tick_result = process_background_tick(
        &mut config,
        temp_dir.path(),
        &mut executor,
        &mut runtime_state,
        &link_index,
        Some(&git_worker),
    );

    let blocks = executor.document.blocks_for_page(&page_key);
    assert_eq!(blocks.len(), 1);
    assert_eq!(blocks[0].text_content(), "pulled content");
    assert!(
        tick_result.file_events_processed,
        "external file event must still be processed"
    );
    assert!(
        tick_result.git_status_updated,
        "git status updates should still be consumed"
    );

    git_worker.shutdown();
}

#[test]
fn process_background_tick_refreshes_git_status_after_external_page_reload() {
    let (temp_dir, mut config, mut executor, mut runtime_state, link_index, page_key, _block_id) =
        setup_runtime();
    let repo = git2::Repository::init(temp_dir.path()).unwrap();
    repo.config()
        .unwrap()
        .set_bool("core.autocrlf", false)
        .unwrap();

    save_page(&mut executor.document, &page_key, temp_dir.path(), &config).unwrap();
    executor.document.mark_page_clean(&page_key);
    let file_path = page_file_path(
        &page_key,
        "Alpha",
        temp_dir.path(),
        &config.persistence,
        false,
    )
    .unwrap();
    let mut index = repo.index().unwrap();
    index
        .add_path(file_path.strip_prefix(temp_dir.path()).unwrap())
        .unwrap();
    index.write().unwrap();
    let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
    let signature = git2::Signature::now("Sinota Test", "sinota-test@example.com").unwrap();
    repo.commit(Some("HEAD"), &signature, &signature, "seed", &tree, &[])
        .unwrap();

    let git_worker = GitWorker::new(temp_dir.path().to_path_buf(), 3600).unwrap();
    let initial_deadline = Instant::now() + Duration::from_secs(2);
    let initial_status = loop {
        if let Some(update) = git_worker.try_recv() {
            break update.status;
        }
        assert!(
            Instant::now() < initial_deadline,
            "initial Git status timed out"
        );
        std::thread::sleep(Duration::from_millis(10));
    };
    assert!(matches!(initial_status, Some(GitStatus::Clean)));

    std::fs::write(&file_path, "- externally modified\n").unwrap();
    runtime_state
        .pending_file_events
        .push_back(FileEvent::Modified(
            page_key.as_str().to_string(),
            file_path,
        ));
    process_background_tick(
        &mut config,
        temp_dir.path(),
        &mut executor,
        &mut runtime_state,
        &link_index,
        Some(&git_worker),
    );
    assert_eq!(
        executor.document.blocks_for_page(&page_key)[0].text_content(),
        "externally modified"
    );

    let refresh_deadline = Instant::now() + Duration::from_secs(2);
    loop {
        if process_background_tick(
            &mut config,
            temp_dir.path(),
            &mut executor,
            &mut runtime_state,
            &link_index,
            Some(&git_worker),
        )
        .git_status_updated
        {
            break;
        }
        assert!(
            Instant::now() < refresh_deadline,
            "reload-triggered Git status refresh timed out"
        );
        std::thread::sleep(Duration::from_millis(10));
    }

    assert!(
        runtime_state
            .last_git_status
            .as_ref()
            .is_some_and(|status| status.text.contains("*1"))
    );
    git_worker.shutdown();
}

#[test]
fn external_reload_normalizes_both_pane_history_directions_before_navigation_restores_them() {
    let (temp_dir, mut config, mut executor, mut runtime_state, link_index, page_key, _old_block) =
        setup_runtime();

    let stale_block = executor
        .document
        .create_block_with_text("removed by reload");
    assert!(
        executor
            .document
            .add_root_block_to_page(&page_key, stale_block)
    );
    save_page(&mut executor.document, &page_key, temp_dir.path(), &config).unwrap();
    executor.document.mark_page_clean(&page_key);
    assert!(
        executor
            .execute(Command::OpenCurrentTargetInReferencePane)
            .success
    );

    let stale_cursor = ViewState::new(
        EditorMode::Edit {
            cursor: Cursor::new(stale_block, 0),
            char_selection: None,
        },
        7,
        Some(3),
    )
    .with_source_reveal_block(Some(stale_block));
    let stale_selection = ViewState::new(
        EditorMode::Select {
            selected_block: Some(stale_block),
            multi_block_selection: None,
            table_row_selection: None,
        },
        11,
        None,
    )
    .with_source_reveal_block(Some(stale_block));
    let stale_visual = ViewState::new(
        EditorMode::Visual {
            anchor: Cursor::new(stale_block, 0),
            head: Cursor::new(stale_block, 0),
        },
        9,
        Some(5),
    )
    .with_source_reveal_block(Some(stale_block));

    for pane_id in [PaneId::Primary, PaneId::Reference] {
        let mut pane = executor.pane_state.pane(pane_id).unwrap().clone();
        pane.navigation_history
            .push(HistoryEntry::new(pane.target.clone(), stale_cursor.clone()));
        pane.navigation_history
            .push(HistoryEntry::new(pane.target.clone(), stale_visual.clone()));
        pane.navigation_history
            .push(HistoryEntry::new(pane.target.clone(), stale_cursor.clone()));
        let restored = pane.navigation_history.navigate_back(HistoryEntry::new(
            pane.target.clone(),
            stale_selection.clone(),
        ));
        assert!(restored.is_some());
        assert!(executor.pane_state.set_pane(pane_id, pane));
    }
    executor.navigation_history = executor.pane_state.primary().navigation_history.clone();

    let file_path = page_file_path(
        &page_key,
        "Alpha",
        temp_dir.path(),
        &config.persistence,
        false,
    )
    .unwrap();
    std::fs::write(&file_path, "- replacement\n").unwrap();
    runtime_state
        .pending_file_events
        .push_back(FileEvent::Modified(
            page_key.as_str().to_string(),
            file_path,
        ));
    process_background_tick(
        &mut config,
        temp_dir.path(),
        &mut executor,
        &mut runtime_state,
        &link_index,
        None,
    );
    assert!(
        executor.document.get_block(&stale_block).is_none(),
        "external replacement must remove the stale block referenced by history"
    );

    for expected_active in [PaneId::Primary, PaneId::Reference] {
        if executor.pane_state.active_pane() != expected_active {
            assert!(executor.execute(Command::FocusOtherPane).success);
        }
        assert!(executor.execute(Command::NavigateBack).success);
        assert_ne!(
            executor
                .editor_mode()
                .cursor()
                .map(|cursor| cursor.block_id),
            Some(stale_block)
        );
        assert_ne!(executor.selected_block(), Some(stale_block));
        assert_eq!(
            executor
                .pane_state
                .pane(expected_active)
                .unwrap()
                .state
                .source_reveal_block,
            None
        );
        assert!(executor.execute(Command::NavigateBack).success);
        assert_ne!(
            executor
                .editor_mode()
                .cursor()
                .map(|cursor| cursor.block_id),
            Some(stale_block)
        );
        assert_ne!(executor.selected_block(), Some(stale_block));
        assert_eq!(
            executor
                .pane_state
                .pane(expected_active)
                .unwrap()
                .state
                .source_reveal_block,
            None
        );
        assert!(executor.execute(Command::NavigateForward).success);
        assert_ne!(
            executor
                .editor_mode()
                .cursor()
                .map(|cursor| cursor.block_id),
            Some(stale_block)
        );
        assert_ne!(executor.selected_block(), Some(stale_block));
        assert!(executor.execute(Command::NavigateForward).success);
        assert_ne!(
            executor
                .editor_mode()
                .cursor()
                .map(|cursor| cursor.block_id),
            Some(stale_block)
        );
        assert_ne!(executor.selected_block(), Some(stale_block));
    }
}

#[test]
fn content_key_cache_refreshes_on_external_reload_and_import_but_not_failed_import() {
    let (temp_dir, mut config, mut executor, mut runtime, link_index, page, block) =
        setup_runtime();
    executor.document.get_block_mut(&block).unwrap().text =
        TextBuffer::from_str("Heading\nold_key:: value");
    executor.document.mark_page_dirty(&page);
    save_page(&mut executor.document, &page, temp_dir.path(), &config).unwrap();
    executor.document.mark_page_clean(&page);
    let keys = crate::core::autocomplete::content_block_keys(&executor.document);
    assert!(keys.iter().any(|key| key == "old_key"));
    let file_path =
        page_file_path(&page, "Alpha", temp_dir.path(), &config.persistence, false).unwrap();

    std::thread::sleep(Duration::from_millis(20));
    let serialized = std::fs::read_to_string(&file_path).unwrap();
    assert!(serialized.contains("old_key"));
    std::fs::write(&file_path, serialized.replace("old_key", "new_key")).unwrap();
    runtime
        .pending_file_events
        .push_back(FileEvent::Modified(page.as_str().into(), file_path.clone()));
    process_background_tick(
        &mut config,
        temp_dir.path(),
        &mut executor,
        &mut runtime,
        &link_index,
        None,
    );
    let keys = crate::core::autocomplete::content_block_keys(&executor.document);
    assert!(!keys.iter().any(|key| key == "old_key"));
    assert!(keys.iter().any(|key| key == "new_key"));

    let imported_key = PageKey::from_name("Imported");
    let mut imported_doc = crate::core::document::Document::new();
    let imported_page = imported_doc
        .get_or_create_page("Imported".into())
        .key
        .clone();
    let imported_block = imported_doc.create_block_with_text("Heading\nimported_key:: value");
    imported_doc.add_root_block_to_page(&imported_page, imported_block);
    imported_doc.mark_page_dirty(&imported_page);
    save_page(&mut imported_doc, &imported_page, temp_dir.path(), &config).unwrap();
    let imported_path = page_file_path(
        &imported_key,
        "Imported",
        temp_dir.path(),
        &config.persistence,
        false,
    )
    .unwrap();
    assert!(
        crate::core::autocomplete::content_block_keys(&executor.document)
            .iter()
            .all(|key| key != "imported_key")
    );
    runtime.pending_file_events.push_back(FileEvent::Modified(
        imported_key.as_str().into(),
        imported_path,
    ));
    process_background_tick(
        &mut config,
        temp_dir.path(),
        &mut executor,
        &mut runtime,
        &link_index,
        None,
    );
    assert!(
        crate::core::autocomplete::content_block_keys(&executor.document)
            .iter()
            .any(|key| key == "imported_key")
    );

    let before_count = executor.document.content_block_key_collection_count.get();
    let before_keys = crate::core::autocomplete::content_block_keys(&executor.document);
    let missing_key = PageKey::from_name("Missing Import");
    let missing_path = temp_dir
        .path()
        .join(&config.persistence.pages_directory)
        .join("Missing Import.md");
    runtime.pending_file_events.push_back(FileEvent::Modified(
        missing_key.as_str().into(),
        missing_path,
    ));
    process_background_tick(
        &mut config,
        temp_dir.path(),
        &mut executor,
        &mut runtime,
        &link_index,
        None,
    );
    let after_keys = crate::core::autocomplete::content_block_keys(&executor.document);
    assert_eq!(
        executor.document.content_block_key_collection_count.get(),
        before_count
    );
    assert_eq!(after_keys, before_keys);
}

#[test]
fn content_key_popup_drops_old_pool_after_background_import_and_deletion() {
    let (temp_dir, mut config, mut executor, mut runtime, link_index, page, target) =
        setup_runtime();
    executor.view_mode = ViewMode::SinglePage(page.clone());
    executor.document.get_block_mut(&target).unwrap().text = TextBuffer::from_str("Heading\n");

    let old_page = PageKey::from_name("Old Keys");
    executor.document.get_or_create_page("Old Keys".into());
    let old_block = executor
        .document
        .create_block_with_text("Source\noldkey:: value");
    executor
        .document
        .add_root_block_to_page(&old_page, old_block);
    executor.document.mark_page_dirty(&old_page);
    save_page(&mut executor.document, &old_page, temp_dir.path(), &config).unwrap();
    executor.document.mark_page_clean(&old_page);
    let old_path = page_file_path(
        &old_page,
        "Old Keys",
        temp_dir.path(),
        &config.persistence,
        false,
    )
    .unwrap();

    crate::core::commands::test_helpers::set_cursor(&mut executor, target, "Heading\n".len());
    executor.execute(Command::InsertText { text: ":".into() });
    executor.execute(Command::InsertText { text: ":".into() });
    executor.execute(Command::InsertText { text: "o".into() });
    let before_rows = crate::app::runtime::input_dispatch::autocomplete::autocomplete_tests::assert_split_render_contains(
        &mut executor, &mut runtime, &link_index, "│oldkey", "",
    );
    assert!(before_rows.iter().any(|line| line.contains("│oldkey")));

    let fresh_page = PageKey::from_name("Fresh Keys");
    let mut fresh_doc = crate::core::document::Document::new();
    let fresh_root = fresh_doc
        .get_or_create_page("Fresh Keys".into())
        .key
        .clone();
    let fresh_block = fresh_doc.create_block_with_text("Source\nfreshkey:: value");
    fresh_doc.add_root_block_to_page(&fresh_root, fresh_block);
    fresh_doc.mark_page_dirty(&fresh_root);
    save_page(&mut fresh_doc, &fresh_root, temp_dir.path(), &config).unwrap();
    let fresh_path = page_file_path(
        &fresh_page,
        "Fresh Keys",
        temp_dir.path(),
        &config.persistence,
        false,
    )
    .unwrap();
    std::fs::remove_file(old_path).unwrap();
    runtime
        .pending_file_events
        .push_back(FileEvent::Modified(fresh_page.as_str().into(), fresh_path));
    process_background_tick(
        &mut config,
        temp_dir.path(),
        &mut executor,
        &mut runtime,
        &link_index,
        None,
    );
    runtime
        .pending_file_events
        .push_back(FileEvent::Deleted(old_page.as_str().into()));
    process_background_tick(
        &mut config,
        temp_dir.path(),
        &mut executor,
        &mut runtime,
        &link_index,
        None,
    );
    process_background_tick(
        &mut config,
        temp_dir.path(),
        &mut executor,
        &mut runtime,
        &link_index,
        None,
    );
    assert!(executor.document.get_page(&old_page).is_none());
    assert!(executor.document.get_page(&fresh_page).is_some());

    executor.execute(Command::InsertText { text: "l".into() });
    let stale_rows = crate::app::runtime::input_dispatch::autocomplete::autocomplete_tests::assert_split_render_contains(
        &mut executor, &mut runtime, &link_index, "Heading", "",
    );
    assert!(!stale_rows.iter().any(|line| line.contains("│oldkey")));
    let unchanged = executor.document.get_block(&target).unwrap().text_content();
    let undo_before = executor.undo_stack_len();
    let mut autocomplete_ui = crate::ui::autocomplete::PageLinkAutocompleteUiState::new();
    let mut should_render = false;
    assert!(!crate::app::runtime::input_dispatch::autocomplete::dispatch_page_link_autocomplete_key_event(
        &crate::ui::input::NormalizedKey {
            code: crate::ui::input::NormalizedKeyCode::Enter,
            modifiers: crate::ui::input::NormalizedModifiers::default(),
        },
        &mut executor,
        &mut runtime,
        &link_index,
        &mut autocomplete_ui,
        &mut should_render,
    ));
    assert_eq!(
        executor.document.get_block(&target).unwrap().text_content(),
        unchanged
    );
    assert_eq!(executor.undo_stack_len(), undo_before);

    for _ in 0..4 {
        executor.execute(Command::DeleteBackward);
    }
    let cursor_offset = executor
        .document
        .get_block(&target)
        .unwrap()
        .text
        .len_bytes();
    crate::core::commands::test_helpers::set_cursor(&mut executor, target, cursor_offset);
    executor.execute(Command::InsertText { text: ":".into() });
    executor.execute(Command::InsertText { text: ":".into() });
    executor.execute(Command::InsertText { text: "f".into() });
    let state = executor.content_block_key_autocomplete.as_ref().unwrap();
    assert!(state.key_pool.iter().any(|key| key == "freshkey"));
    assert!(!state.key_pool.iter().any(|key| key == "oldkey"));
    let fresh_rows = crate::app::runtime::input_dispatch::autocomplete::autocomplete_tests::assert_split_render_contains(
        &mut executor, &mut runtime, &link_index, "│freshkey", "",
    );
    assert!(fresh_rows.iter().any(|line| line.contains("│freshkey")));
}
