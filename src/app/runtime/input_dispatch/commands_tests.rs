use super::*;
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use crate::core::clipboard::{
    ClipboardBackend, ClipboardError, ClipboardImageData, clear_test_backend, set_test_backend,
};
use crate::core::commands::EditorMode;
use crate::core::config::AppConfig;
use crate::core::document::PageKey;
use crate::core::index::LinkIndex;
use crate::core::view_mode::{DateRange, ViewMode};
use crate::core::view_state::PaneId;
use crate::ui::input::{NormalizedKey, NormalizedKeyCode, NormalizedModifiers};
use crate::ui::keymap_config::KeymapConfig;

fn tracking_core_clock_before_open_interval() -> chrono::DateTime<chrono::Utc> {
    chrono::DateTime::<chrono::Utc>::from_timestamp(946_684_800, 0).unwrap()
}

#[derive(Default)]
struct TestClipboard {
    text: String,
}

impl ClipboardBackend for TestClipboard {
    fn get_text(&mut self) -> Result<String, ClipboardError> {
        Ok(self.text.clone())
    }

    fn set_text(&mut self, text: &str) -> Result<(), ClipboardError> {
        self.text = text.to_string();
        Ok(())
    }

    fn get_html(&mut self) -> Result<Option<String>, ClipboardError> {
        Ok(None)
    }

    fn get_image(&mut self) -> Result<Option<ClipboardImageData>, ClipboardError> {
        Ok(None)
    }
}

struct SharedChooserClipboard {
    text: Rc<RefCell<String>>,
    fail_set: bool,
}

impl ClipboardBackend for SharedChooserClipboard {
    fn get_text(&mut self) -> Result<String, ClipboardError> {
        Ok(self.text.borrow().clone())
    }

    fn set_text(&mut self, text: &str) -> Result<(), ClipboardError> {
        if self.fail_set {
            return Err(ClipboardError::new("clipboard unavailable"));
        }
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

fn test_runtime_state_and_executor() -> (CommandExecutor, AppRuntimeState, AppConfig) {
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let executor = CommandExecutor::new(link_index, 1000);

    let mut config = AppConfig::load_from_path(Path::new(
        "/tmp/sinota-test-command-list-nonexistent-config.toml",
    ));
    config.reload.enabled = false;
    let runtime_state =
        AppRuntimeState::new(&config, config.visual.clone(), Path::new("/tmp"), &executor);
    (executor, runtime_state, config)
}

fn preprocess_root_event_for_task_dialog_test(
    event: crossterm::event::Event,
    executor: &mut CommandExecutor,
    runtime: &mut AppRuntimeState,
    config: &AppConfig,
    keymap: &mut Keymap,
    pending_alt_escape: &mut Option<std::time::Instant>,
) -> (
    crate::app::runtime::input_dispatch::RootInputEvent,
    crate::app::runtime::input_dispatch::TaskDialogRootEventOwnership,
) {
    let mut width = 80;
    let mut should_render = false;
    let root_event = crate::app::runtime::input_dispatch::dispatch_root_input_event(
        event,
        config,
        executor,
        runtime,
        &mut width,
        &mut should_render,
    );
    let ownership = crate::app::runtime::input_dispatch::preprocess_task_dialog_root_event(
        &root_event,
        runtime,
        keymap,
        pending_alt_escape,
    );
    (root_event, ownership)
}

#[test]
fn task_property_root_event_ownership_preserves_dialog_input_and_command_boundary() {
    use crate::core::commands::{Command, EditorMode};
    use crossterm::event::{
        Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
    };

    let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
    let page = PageKey::from_name("Root-owned task dialogs");
    executor
        .document
        .get_or_create_page(page.as_str().to_string());
    let due_task = executor
        .document
        .create_block_with_text("TODO due root path");
    let priority_task = executor
        .document
        .create_block_with_text("TODO priority root path\npriority:: high");
    executor.document.add_root_block_to_page(&page, due_task);
    executor
        .document
        .add_root_block_to_page(&page, priority_task);
    executor.document.clear_all_dirty_flags();
    assert!(executor.execute(Command::OpenTasksOverview).success);

    let due_source_before = executor
        .document
        .get_block(&due_task)
        .unwrap()
        .text
        .to_string();
    let due_history_before = executor.undo_stack_len();
    let mut keymap = Keymap::arrow_first();
    let mut pending_alt_escape = None;
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(due_task),
        multi_block_selection: None,
        table_row_selection: None,
    });
    let (event, ownership) = preprocess_root_event_for_task_dialog_test(
        Event::Key(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE)),
        &mut executor,
        &mut runtime,
        &config,
        &mut keymap,
        &mut pending_alt_escape,
    );
    assert_eq!(
        ownership,
        crate::app::runtime::input_dispatch::TaskDialogRootEventOwnership::Unclaimed
    );
    if let crate::app::runtime::input_dispatch::RootInputEvent::KeyPress(key) = event {
        dispatch_actual_key_for_test(
            NormalizedKey::from_crossterm(key),
            &mut keymap,
            &mut executor,
            &mut runtime,
            &config,
        );
    } else {
        panic!("root key conversion must preserve d as a key press");
    }
    assert!(runtime.task_due_dialog.is_some());

    let (event, ownership) = preprocess_root_event_for_task_dialog_test(
        Event::Paste("2026-11-07".to_string()),
        &mut executor,
        &mut runtime,
        &config,
        &mut keymap,
        &mut pending_alt_escape,
    );
    assert_eq!(
        ownership,
        crate::app::runtime::input_dispatch::TaskDialogRootEventOwnership::Consumed
    );
    assert!(matches!(
        event,
        crate::app::runtime::input_dispatch::RootInputEvent::Paste(_)
    ));
    assert_eq!(
        runtime.task_due_dialog.as_ref().unwrap().input,
        "2026-11-07"
    );
    let selected_before_mouse = executor.selected_block();
    let (_, ownership) = preprocess_root_event_for_task_dialog_test(
        Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: 2,
            row: 2,
            modifiers: KeyModifiers::NONE,
        }),
        &mut executor,
        &mut runtime,
        &config,
        &mut keymap,
        &mut pending_alt_escape,
    );
    assert_eq!(
        ownership,
        crate::app::runtime::input_dispatch::TaskDialogRootEventOwnership::Consumed
    );
    assert_eq!(executor.selected_block(), selected_before_mouse);
    assert_eq!(
        executor
            .document
            .get_block(&due_task)
            .unwrap()
            .text
            .to_string(),
        due_source_before
    );
    assert_eq!(executor.undo_stack_len(), due_history_before);
    let (event, ownership) = preprocess_root_event_for_task_dialog_test(
        Event::Key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)),
        &mut executor,
        &mut runtime,
        &config,
        &mut keymap,
        &mut pending_alt_escape,
    );
    assert_eq!(
        ownership,
        crate::app::runtime::input_dispatch::TaskDialogRootEventOwnership::Key
    );
    if let crate::app::runtime::input_dispatch::RootInputEvent::KeyPress(key) = event {
        dispatch_due_dialog_key_through_root_priority(
            &NormalizedKey::from_crossterm(key),
            &mut executor,
            &mut runtime,
            &config,
        );
    }
    assert!(
        executor
            .document
            .get_block(&due_task)
            .unwrap()
            .text
            .to_string()
            .contains("due:: 2026-11-07")
    );
    assert!(runtime.task_due_dialog.is_none());

    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(priority_task),
        multi_block_selection: None,
        table_row_selection: None,
    });
    let priority_source_before = executor
        .document
        .get_block(&priority_task)
        .unwrap()
        .text
        .to_string();
    let priority_history_before = executor.undo_stack_len();
    let (event, ownership) = preprocess_root_event_for_task_dialog_test(
        Event::Key(KeyEvent::new(KeyCode::Char('p'), KeyModifiers::NONE)),
        &mut executor,
        &mut runtime,
        &config,
        &mut keymap,
        &mut pending_alt_escape,
    );
    assert_eq!(
        ownership,
        crate::app::runtime::input_dispatch::TaskDialogRootEventOwnership::Unclaimed
    );
    if let crate::app::runtime::input_dispatch::RootInputEvent::KeyPress(key) = event {
        dispatch_actual_key_for_test(
            NormalizedKey::from_crossterm(key),
            &mut keymap,
            &mut executor,
            &mut runtime,
            &config,
        );
    }
    assert!(runtime.task_priority_dialog.is_some());
    let (_, ownership) = preprocess_root_event_for_task_dialog_test(
        Event::Paste("ignored priority paste".to_string()),
        &mut executor,
        &mut runtime,
        &config,
        &mut keymap,
        &mut pending_alt_escape,
    );
    assert_eq!(
        ownership,
        crate::app::runtime::input_dispatch::TaskDialogRootEventOwnership::Consumed
    );
    pending_alt_escape = Some(std::time::Instant::now());
    let (event, ownership) = preprocess_root_event_for_task_dialog_test(
        Event::Key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)),
        &mut executor,
        &mut runtime,
        &config,
        &mut keymap,
        &mut pending_alt_escape,
    );
    assert_eq!(
        ownership,
        crate::app::runtime::input_dispatch::TaskDialogRootEventOwnership::Key
    );
    assert!(pending_alt_escape.is_none());
    if let crate::app::runtime::input_dispatch::RootInputEvent::KeyPress(key) = event {
        dispatch_task_priority_key_through_root_priority(
            &NormalizedKey::from_crossterm(key),
            &mut executor,
            &mut runtime,
            &config,
        );
    }
    assert!(runtime.task_priority_dialog.is_none());
    assert_eq!(
        executor
            .document
            .get_block(&priority_task)
            .unwrap()
            .text
            .to_string(),
        priority_source_before
    );
    assert_eq!(executor.undo_stack_len(), priority_history_before);

    let (event, ownership) = preprocess_root_event_for_task_dialog_test(
        Event::Key(KeyEvent::new(KeyCode::Char('p'), KeyModifiers::NONE)),
        &mut executor,
        &mut runtime,
        &config,
        &mut keymap,
        &mut pending_alt_escape,
    );
    assert_eq!(
        ownership,
        crate::app::runtime::input_dispatch::TaskDialogRootEventOwnership::Unclaimed
    );
    if let crate::app::runtime::input_dispatch::RootInputEvent::KeyPress(key) = event {
        dispatch_actual_key_for_test(
            NormalizedKey::from_crossterm(key),
            &mut keymap,
            &mut executor,
            &mut runtime,
            &config,
        );
    }
    for key in [KeyCode::Down, KeyCode::Enter] {
        let (event, ownership) = preprocess_root_event_for_task_dialog_test(
            Event::Key(KeyEvent::new(key, KeyModifiers::NONE)),
            &mut executor,
            &mut runtime,
            &config,
            &mut keymap,
            &mut pending_alt_escape,
        );
        assert_eq!(
            ownership,
            crate::app::runtime::input_dispatch::TaskDialogRootEventOwnership::Key
        );
        if let crate::app::runtime::input_dispatch::RootInputEvent::KeyPress(key) = event {
            dispatch_task_priority_key_through_root_priority(
                &NormalizedKey::from_crossterm(key),
                &mut executor,
                &mut runtime,
                &config,
            );
        }
    }
    assert!(runtime.task_priority_dialog.is_none());
    assert!(
        executor
            .document
            .get_block(&priority_task)
            .unwrap()
            .text
            .to_string()
            .contains("priority:: normal")
    );
}

#[test]
fn task_dialog_plain_escape_decision_routes_due_and_priority_before_other_escape_owners() {
    use crate::core::commands::{Command, EditorMode};
    use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};

    let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
    let page = PageKey::from_name("Plain Escape ownership");
    executor
        .document
        .get_or_create_page(page.as_str().to_string());
    let due_task = executor
        .document
        .create_block_with_text("TODO Escape due\npriority:: high");
    executor.document.add_root_block_to_page(&page, due_task);
    executor.document.clear_all_dirty_flags();
    assert!(executor.execute(Command::OpenTasksOverview).success);
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(due_task),
        multi_block_selection: None,
        table_row_selection: None,
    });

    let mut keymap = Keymap::arrow_first();
    let mut pending_alt_escape: Option<std::time::Instant>;
    let mut rename_page_dialog = crate::ui::page_lifecycle_dialog::RenamePageDialogState::new();
    let mut delete_page_dialog = crate::ui::page_lifecycle_dialog::DeletePageDialogState::new();
    let mut move_page_dialog =
        crate::ui::page_lifecycle_dialog::MovePageToWorkspaceDialogState::new();
    let mut workspace_switcher = crate::ui::workspace_switcher::WorkspaceSwitcherState::new();
    let mut command_list = crate::ui::command_list::CommandListState::new();
    let mut quick_open = crate::ui::quick_open::QuickOpenState::new(20);
    for (open_key, task_dialog_is_due) in [('d', true), ('p', false)] {
        if task_dialog_is_due {
            dispatch_actual_key_for_test(
                NormalizedKey::char(open_key),
                &mut keymap,
                &mut executor,
                &mut runtime,
                &config,
            );
            assert!(runtime.task_due_dialog.is_some());
        } else {
            dispatch_actual_key_for_test(
                NormalizedKey::char(open_key),
                &mut keymap,
                &mut executor,
                &mut runtime,
                &config,
            );
            assert!(runtime.task_priority_dialog.is_some());
        }

        let context = crate::ui::tui::KeymapContext::from_executor(&executor, false, false, false);
        let _ = keymap.map_with_full_context(
            &NormalizedKey::new(NormalizedKeyCode::Char('k'), NormalizedModifiers::ctrl()),
            &context,
        );
        assert!(
            keymap.has_pending(),
            "escape precheck requires pending keymap state"
        );
        pending_alt_escape = Some(std::time::Instant::now());
        let editor_mode_before = executor.editor_mode();
        let source_before = executor
            .document
            .get_block(&due_task)
            .unwrap()
            .text
            .to_string();
        let history_before = executor.undo_stack_len();
        let mut width = 80;
        let mut should_render = true;
        let root_event = crate::app::runtime::input_dispatch::dispatch_root_input_event(
            Event::Key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)),
            &config,
            &mut executor,
            &mut runtime,
            &mut width,
            &mut should_render,
        );
        let precheck = crate::app::runtime::runner::preprocess_plain_escape(
            &root_event,
            false,
            crate::app::runtime::runner::PlainEscapePrecheckContext {
                keymap: &mut keymap,
                pending_alt_escape: &mut pending_alt_escape,
                runtime_state: &mut runtime,
                rename_page_dialog: &mut rename_page_dialog,
                delete_page_dialog: &mut delete_page_dialog,
                move_page_dialog: &mut move_page_dialog,
                workspace_switcher: &mut workspace_switcher,
                command_list: &mut command_list,
                quick_open: &mut quick_open,
                should_render: &mut should_render,
            },
        );
        assert_eq!(
            precheck,
            crate::app::runtime::runner::PlainEscapePrecheckResult::PassToDialog
        );
        assert!(!keymap.has_pending());
        assert!(pending_alt_escape.is_none());
        assert!(should_render, "dialog Escape must not skip the input event");
        let ownership = crate::app::runtime::input_dispatch::preprocess_task_dialog_root_event(
            &root_event,
            &mut runtime,
            &mut keymap,
            &mut pending_alt_escape,
        );
        assert_eq!(
            ownership,
            crate::app::runtime::input_dispatch::TaskDialogRootEventOwnership::Key
        );
        let normalized = match &root_event {
            crate::app::runtime::input_dispatch::RootInputEvent::KeyPress(key_event) => {
                NormalizedKey::from_crossterm(*key_event)
            }
            _ => panic!("Escape must remain a normalized root key event"),
        };
        dispatch_task_dialog_key_through_root_priority(
            &normalized,
            &mut executor,
            &mut runtime,
            &config,
        );
        assert!(runtime.task_due_dialog.is_none());
        assert!(runtime.task_priority_dialog.is_none());
        assert_eq!(executor.selected_block(), Some(due_task));
        assert_eq!(executor.editor_mode(), editor_mode_before);
        assert_eq!(
            executor
                .document
                .get_block(&due_task)
                .unwrap()
                .text
                .to_string(),
            source_before
        );
        assert_eq!(executor.undo_stack_len(), history_before);
    }
}

#[test]
fn cockpit_registered_arrow_dispatch_clamps_and_enter_opens_selected_source() {
    use crate::core::commands::{Command, EditorMode};
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
    let page = PageKey::from_name("Arrow dispatch source");
    executor
        .document
        .get_or_create_page(page.as_str().to_string());
    let first = executor.document.create_block_with_text("TODO first");
    let last = executor.document.create_block_with_text("DOING last");
    executor.document.add_root_block_to_page(&page, first);
    executor.document.add_root_block_to_page(&page, last);
    executor.document.clear_all_dirty_flags();
    assert!(executor.execute(Command::OpenTasksOverview).success);

    let mut keymap = Keymap::arrow_first();
    let before_text = executor.document.get_block(&last).unwrap().text.to_string();
    let undo_before = executor.undo_stack_len();
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(last),
        multi_block_selection: None,
        table_row_selection: None,
    });
    for _ in 0..3 {
        dispatch_actual_key_for_test(
            NormalizedKey::from_crossterm(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE)),
            &mut keymap,
            &mut executor,
            &mut runtime,
            &config,
        );
        assert_eq!(executor.selected_block(), Some(last));
    }
    assert_eq!(executor.undo_stack_len(), undo_before);
    assert_eq!(
        executor.document.get_block(&last).unwrap().text.to_string(),
        before_text
    );
    assert!(executor.document.pages().all(|source| !source.dirty));

    dispatch_actual_key_for_test(
        NormalizedKey::from_crossterm(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)),
        &mut keymap,
        &mut executor,
        &mut runtime,
        &config,
    );
    assert_eq!(executor.view_mode, ViewMode::single_page(page));
    assert_eq!(executor.active_block_id(), Some(last));
    assert!(matches!(executor.editor_mode(), EditorMode::Edit { .. }));

    let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
    let page = PageKey::from_name("Arrow dispatch first source");
    executor
        .document
        .get_or_create_page(page.as_str().to_string());
    let first = executor
        .document
        .create_block_with_text("TODO first original");
    let next = executor.document.create_block_with_text("DOING next");
    executor.document.add_root_block_to_page(&page, first);
    executor.document.add_root_block_to_page(&page, next);
    executor.document.clear_all_dirty_flags();
    assert!(executor.execute(Command::OpenTasksOverview).success);

    let mut keymap = Keymap::arrow_first();
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(first),
        multi_block_selection: None,
        table_row_selection: None,
    });
    let before_text = executor
        .document
        .get_block(&first)
        .unwrap()
        .text
        .to_string();
    let undo_before = executor.undo_stack_len();
    for _ in 0..3 {
        dispatch_actual_key_for_test(
            NormalizedKey::from_crossterm(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE)),
            &mut keymap,
            &mut executor,
            &mut runtime,
            &config,
        );
        assert_eq!(executor.selected_block(), Some(first));
    }
    assert_eq!(executor.undo_stack_len(), undo_before);
    assert_eq!(
        executor
            .document
            .get_block(&first)
            .unwrap()
            .text
            .to_string(),
        before_text
    );
    assert!(executor.document.pages().all(|source| !source.dirty));

    dispatch_actual_key_for_test(
        NormalizedKey::from_crossterm(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)),
        &mut keymap,
        &mut executor,
        &mut runtime,
        &config,
    );
    assert_eq!(executor.view_mode, ViewMode::single_page(page));
    assert_eq!(executor.active_block_id(), Some(first));
    assert!(matches!(executor.editor_mode(), EditorMode::Edit { .. }));
}

#[test]
fn cockpit_g_and_c_dispatch_to_session_toggle_commands_from_root_input() {
    use crate::core::commands::{Command, EditorMode};

    let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
    let page = PageKey::from_name("Cockpit toggles");
    executor
        .document
        .get_or_create_page(page.as_str().to_string());
    let open_task = executor.document.create_block_with_text("TODO open");
    let done_task = executor.document.create_block_with_text("DONE done");
    executor.document.add_root_block_to_page(&page, open_task);
    executor.document.add_root_block_to_page(&page, done_task);
    executor.document.clear_all_dirty_flags();
    assert!(executor.execute(Command::OpenTasksOverview).success);
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(open_task),
        multi_block_selection: None,
        table_row_selection: None,
    });
    let mut keymap = Keymap::arrow_first();
    let undo_len = executor.undo_stack_len();
    let history = executor.navigation_history.clone();
    dispatch_actual_key_for_test(
        NormalizedKey::char('g'),
        &mut keymap,
        &mut executor,
        &mut runtime,
        &config,
    );
    assert_eq!(
        executor.tasks_overview_options().grouping,
        crate::core::view_mode::TasksOverviewGrouping::SourcePage
    );
    assert_eq!(executor.selected_block(), Some(open_task));
    dispatch_actual_key_for_test(
        NormalizedKey::char('c'),
        &mut keymap,
        &mut executor,
        &mut runtime,
        &config,
    );
    assert!(executor.tasks_overview_options().show_completed);
    assert!(
        executor
            .collect_tasks_overview_projection()
            .iter()
            .any(|row| row.source_block_id() == Some(done_task))
    );
    assert_eq!(executor.undo_stack_len(), undo_len);
    assert_eq!(executor.navigation_history, history);
    assert!(executor.document.pages().all(|page| !page.dirty));

    executor.view_mode = ViewMode::single_page(page);
    executor.set_editor_mode(EditorMode::Edit {
        cursor: crate::core::cursor::Cursor::new(open_task, 0),
        char_selection: None,
    });
    dispatch_actual_key_for_test(
        NormalizedKey::char('g'),
        &mut keymap,
        &mut executor,
        &mut runtime,
        &config,
    );
    assert!(
        executor
            .document
            .get_block(&open_task)
            .unwrap()
            .text
            .to_string()
            .starts_with('g')
    );
}

#[test]
fn cockpit_priority_dialog_confirms_with_undo_redo_and_escape_cancels() {
    use crate::core::commands::{Command, EditorMode};
    use crate::core::format::TaskPriority;

    let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
    let page = PageKey::from_name("Priority dialog");
    executor
        .document
        .get_or_create_page(page.as_str().to_string());
    let task = executor
        .document
        .create_block_with_text("TODO priority target\npriority:: high\ndue:: 2026-11-07");
    executor.document.add_root_block_to_page(&page, task);
    executor.document.clear_all_dirty_flags();
    assert!(executor.execute(Command::OpenTasksOverview).success);
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(task),
        multi_block_selection: None,
        table_row_selection: None,
    });
    let original = executor.document.get_block(&task).unwrap().text.to_string();
    let block_count = executor.document.blocks().count();
    let undo_before = executor.undo_stack_len();
    dispatch_task_priority_key_through_root_priority(
        &NormalizedKey::char('p'),
        &mut executor,
        &mut runtime,
        &config,
    );
    assert!(runtime.task_priority_dialog.is_some());
    assert!(runtime.task_due_dialog.is_none());
    assert_eq!(
        runtime
            .task_priority_dialog
            .as_ref()
            .unwrap()
            .selected_priority(),
        TaskPriority::High
    );
    dispatch_task_priority_key_through_root_priority(
        &NormalizedKey::bare(NormalizedKeyCode::Down),
        &mut executor,
        &mut runtime,
        &config,
    );
    dispatch_task_priority_key_through_root_priority(
        &NormalizedKey::bare(NormalizedKeyCode::Up),
        &mut executor,
        &mut runtime,
        &config,
    );
    assert_eq!(
        runtime
            .task_priority_dialog
            .as_ref()
            .unwrap()
            .selected_priority(),
        TaskPriority::High
    );
    dispatch_task_priority_key_through_root_priority(
        &NormalizedKey::bare(NormalizedKeyCode::Down),
        &mut executor,
        &mut runtime,
        &config,
    );
    dispatch_task_priority_key_through_root_priority(
        &NormalizedKey::bare(NormalizedKeyCode::Enter),
        &mut executor,
        &mut runtime,
        &config,
    );
    let changed = executor.document.get_block(&task).unwrap().text.to_string();
    assert!(changed.contains("priority:: normal"));
    assert!(changed.contains("due:: 2026-11-07"));
    assert!(runtime.task_priority_dialog.is_none());
    assert_eq!(executor.undo_stack_len(), undo_before + 1);
    assert_eq!(executor.document.blocks().count(), block_count);
    assert!(executor.document.get_page(&page).unwrap().dirty);
    assert!(
        executor
            .collect_tasks_overview_projection()
            .iter()
            .any(|row| row.source_block_id() == Some(task))
    );

    assert!(executor.execute(Command::Undo).success);
    assert_eq!(
        executor.document.get_block(&task).unwrap().text.to_string(),
        original
    );
    assert!(executor.execute(Command::Redo).success);
    assert_eq!(
        executor.document.get_block(&task).unwrap().text.to_string(),
        changed
    );

    let history_before_cancel = executor.undo_stack_len();
    dispatch_task_priority_key_through_root_priority(
        &NormalizedKey::char('p'),
        &mut executor,
        &mut runtime,
        &config,
    );
    dispatch_task_priority_key_through_root_priority(
        &NormalizedKey::bare(NormalizedKeyCode::Down),
        &mut executor,
        &mut runtime,
        &config,
    );
    dispatch_task_priority_key_through_root_priority(
        &NormalizedKey::bare(NormalizedKeyCode::Escape),
        &mut executor,
        &mut runtime,
        &config,
    );
    assert!(runtime.task_priority_dialog.is_none());
    assert_eq!(
        executor.document.get_block(&task).unwrap().text.to_string(),
        changed
    );
    assert_eq!(executor.undo_stack_len(), history_before_cancel);
}

#[test]
fn priority_dialog_invalid_and_stale_sources_fail_closed_and_due_remains_available() {
    use crate::core::commands::{Command, EditorMode};

    let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
    let page = PageKey::from_name("Priority safety");
    executor
        .document
        .get_or_create_page(page.as_str().to_string());
    let invalid = executor.document.create_block_with_text(
        "TODO invalid priority\npriority:: high\nPriority:: low\ndue:: 2026-11-07",
    );
    let other = executor.document.create_block_with_text("TODO other task");
    executor.document.add_root_block_to_page(&page, invalid);
    executor.document.add_root_block_to_page(&page, other);
    assert!(executor.execute(Command::OpenTasksOverview).success);
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(invalid),
        multi_block_selection: None,
        table_row_selection: None,
    });
    let mut keymap = Keymap::arrow_first();
    dispatch_actual_key_for_test(
        NormalizedKey::char('p'),
        &mut keymap,
        &mut executor,
        &mut runtime,
        &config,
    );
    assert!(runtime.task_priority_dialog.is_none());
    assert!(
        runtime
            .flash_message
            .as_deref()
            .is_some_and(|message| message.contains("priority"))
    );
    dispatch_actual_key_for_test(
        NormalizedKey::char('d'),
        &mut keymap,
        &mut executor,
        &mut runtime,
        &config,
    );
    assert!(runtime.task_due_dialog.is_some());
    dispatch_task_priority_key_through_root_priority(
        &NormalizedKey::bare(NormalizedKeyCode::Escape),
        &mut executor,
        &mut runtime,
        &config,
    );
    assert!(runtime.task_due_dialog.is_none());

    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(other),
        multi_block_selection: None,
        table_row_selection: None,
    });
    dispatch_actual_key_for_test(
        NormalizedKey::char('p'),
        &mut keymap,
        &mut executor,
        &mut runtime,
        &config,
    );
    assert!(runtime.task_priority_dialog.is_some());
    let absent_priority_text = executor
        .document
        .get_block(&other)
        .unwrap()
        .text
        .to_string();
    let absent_priority_history = executor.undo_stack_len();
    dispatch_task_priority_key_through_root_priority(
        &NormalizedKey::bare(NormalizedKeyCode::Enter),
        &mut executor,
        &mut runtime,
        &config,
    );
    assert!(runtime.task_priority_dialog.is_none());
    assert_eq!(
        executor
            .document
            .get_block(&other)
            .unwrap()
            .text
            .to_string(),
        absent_priority_text
    );
    assert_eq!(executor.undo_stack_len(), absent_priority_history);
    dispatch_actual_key_for_test(
        NormalizedKey::char('p'),
        &mut keymap,
        &mut executor,
        &mut runtime,
        &config,
    );
    assert!(runtime.task_priority_dialog.is_some());
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(invalid),
        multi_block_selection: None,
        table_row_selection: None,
    });
    let text_before = executor
        .document
        .get_block(&other)
        .unwrap()
        .text
        .to_string();
    let history_before = executor.undo_stack_len();
    dispatch_task_priority_key_through_root_priority(
        &NormalizedKey::bare(NormalizedKeyCode::Down),
        &mut executor,
        &mut runtime,
        &config,
    );
    dispatch_task_priority_key_through_root_priority(
        &NormalizedKey::bare(NormalizedKeyCode::Enter),
        &mut executor,
        &mut runtime,
        &config,
    );
    assert_eq!(
        executor
            .document
            .get_block(&other)
            .unwrap()
            .text
            .to_string(),
        text_before
    );
    assert_eq!(executor.undo_stack_len(), history_before);
    assert!(runtime.task_priority_dialog.is_some());
    assert!(
        runtime
            .flash_message
            .as_deref()
            .is_some_and(|message| message.contains("changed"))
    );
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(other),
        multi_block_selection: None,
        table_row_selection: None,
    });
    let externally_changed = "TODO externally changed";
    executor.document.get_block_mut(&other).unwrap().text =
        crate::core::text::TextBuffer::from_str(externally_changed);
    dispatch_task_priority_key_through_root_priority(
        &NormalizedKey::bare(NormalizedKeyCode::Enter),
        &mut executor,
        &mut runtime,
        &config,
    );
    assert_eq!(
        executor
            .document
            .get_block(&other)
            .unwrap()
            .text
            .to_string(),
        externally_changed
    );
    assert_eq!(executor.undo_stack_len(), history_before);
    assert!(executor.document.remove_root_block(&other));
    dispatch_task_priority_key_through_root_priority(
        &NormalizedKey::bare(NormalizedKeyCode::Enter),
        &mut executor,
        &mut runtime,
        &config,
    );
    assert_eq!(executor.undo_stack_len(), history_before);
    assert!(runtime.task_priority_dialog.is_some());
}

#[test]
fn priority_key_is_cockpit_select_only_and_plain_edit_p_stays_text() {
    use crate::core::commands::{Command, EditorMode};
    use crate::core::cursor::Cursor;

    let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
    let page = PageKey::from_name("Priority key scope");
    executor
        .document
        .get_or_create_page(page.as_str().to_string());
    let ordinary = executor.document.create_block_with_text("ordinary text");
    let task = executor
        .document
        .create_block_with_text("TODO letter scope");
    executor.document.add_root_block_to_page(&page, ordinary);
    executor.document.add_root_block_to_page(&page, task);
    executor.view_mode = ViewMode::single_page(page.clone());
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(ordinary, 0),
        char_selection: None,
    });
    let mut keymap = Keymap::arrow_first();
    dispatch_actual_key_for_test(
        NormalizedKey::char('p'),
        &mut keymap,
        &mut executor,
        &mut runtime,
        &config,
    );
    assert!(
        executor
            .document
            .get_block(&ordinary)
            .unwrap()
            .text
            .to_string()
            .starts_with('p')
    );
    assert!(runtime.task_priority_dialog.is_none());

    assert!(executor.execute(Command::OpenTasksOverview).success);
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(task),
        multi_block_selection: None,
        table_row_selection: None,
    });
    dispatch_actual_key_for_test(
        NormalizedKey::char('p'),
        &mut keymap,
        &mut executor,
        &mut runtime,
        &config,
    );
    assert!(runtime.task_priority_dialog.is_some());
    assert!(runtime.task_due_dialog.is_none());
}

#[test]
fn cockpit_due_dialog_confirms_source_transaction_and_escape_cancels() {
    use crate::core::commands::{Command, EditorMode};

    let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
    let page = PageKey::from_name("Due dialog");
    executor
        .document
        .get_or_create_page(page.as_str().to_string());
    let task = executor.document.create_block_with_text("TODO due target");
    executor.document.add_root_block_to_page(&page, task);
    executor.document.clear_all_dirty_flags();
    assert!(executor.execute(Command::OpenTasksOverview).success);
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(task),
        multi_block_selection: None,
        table_row_selection: None,
    });
    let document_block_count = executor.document.blocks().count();
    let undo_before = executor.undo_stack_len();
    dispatch_due_dialog_key_through_root_priority(
        &NormalizedKey::char('d'),
        &mut executor,
        &mut runtime,
        &config,
    );
    assert!(runtime.task_due_dialog.is_some());
    assert_eq!(runtime.task_due_dialog.as_ref().unwrap().input, "");
    dispatch_due_dialog_key_through_root_priority(
        &NormalizedKey::bare(NormalizedKeyCode::Enter),
        &mut executor,
        &mut runtime,
        &config,
    );
    assert!(runtime.task_due_dialog.is_some());
    assert_eq!(executor.undo_stack_len(), undo_before);
    assert_eq!(
        executor.document.get_block(&task).unwrap().text.to_string(),
        "TODO due target"
    );
    for ch in "2026-11-07".chars() {
        dispatch_due_dialog_key_through_root_priority(
            &NormalizedKey::char(ch),
            &mut executor,
            &mut runtime,
            &config,
        );
    }
    dispatch_due_dialog_key_through_root_priority(
        &NormalizedKey::bare(NormalizedKeyCode::Left),
        &mut executor,
        &mut runtime,
        &config,
    );
    assert_eq!(runtime.task_due_dialog.as_ref().unwrap().cursor, 9);
    dispatch_due_dialog_key_through_root_priority(
        &NormalizedKey::bare(NormalizedKeyCode::Home),
        &mut executor,
        &mut runtime,
        &config,
    );
    assert_eq!(runtime.task_due_dialog.as_ref().unwrap().cursor, 0);
    dispatch_due_dialog_key_through_root_priority(
        &NormalizedKey::bare(NormalizedKeyCode::Right),
        &mut executor,
        &mut runtime,
        &config,
    );
    dispatch_due_dialog_key_through_root_priority(
        &NormalizedKey::bare(NormalizedKeyCode::End),
        &mut executor,
        &mut runtime,
        &config,
    );
    assert_eq!(runtime.task_due_dialog.as_ref().unwrap().cursor, 10);
    dispatch_due_dialog_key_through_root_priority(
        &NormalizedKey::bare(NormalizedKeyCode::Enter),
        &mut executor,
        &mut runtime,
        &config,
    );
    let saved_text = executor.document.get_block(&task).unwrap().text.to_string();
    assert!(saved_text.contains("due:: 2026-11-07"));
    assert!(runtime.task_due_dialog.is_none());
    assert_eq!(executor.undo_stack_len(), undo_before + 1);
    assert_eq!(executor.document.blocks().count(), document_block_count);
    assert!(executor.document.get_page(&page).unwrap().dirty);
    assert!(
        executor
            .collect_tasks_overview_projection()
            .iter()
            .any(|row| row.source_block_id() == Some(task))
    );

    executor.document.clear_all_dirty_flags();
    let text_before_cancel = executor.document.get_block(&task).unwrap().text.to_string();
    let history_before_cancel = executor.undo_stack_len();
    dispatch_due_dialog_key_through_root_priority(
        &NormalizedKey::char('d'),
        &mut executor,
        &mut runtime,
        &config,
    );
    dispatch_due_dialog_key_through_root_priority(
        &NormalizedKey::bare(NormalizedKeyCode::Escape),
        &mut executor,
        &mut runtime,
        &config,
    );
    assert!(runtime.task_due_dialog.is_none());
    assert_eq!(
        executor.document.get_block(&task).unwrap().text.to_string(),
        text_before_cancel
    );
    assert_eq!(executor.undo_stack_len(), history_before_cancel);
    assert!(!executor.document.get_page(&page).unwrap().dirty);
}

#[test]
fn due_dialog_tab_removes_due_and_stale_source_fails_closed() {
    use crate::core::commands::{Command, EditorMode};

    let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
    let page = PageKey::from_name("Due removal");
    executor
        .document
        .get_or_create_page(page.as_str().to_string());
    let task = executor
        .document
        .create_block_with_text("TODO removable\ndue:: 2026-11-07");
    executor.document.add_root_block_to_page(&page, task);
    executor.document.clear_all_dirty_flags();
    assert!(executor.execute(Command::OpenTasksOverview).success);
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(task),
        multi_block_selection: None,
        table_row_selection: None,
    });
    let mut keymap = Keymap::arrow_first();
    dispatch_actual_key_for_test(
        NormalizedKey::char('d'),
        &mut keymap,
        &mut executor,
        &mut runtime,
        &config,
    );
    assert_eq!(
        runtime.task_due_dialog.as_ref().unwrap().input,
        "2026-11-07"
    );
    dispatch_due_dialog_key_through_root_priority(
        &NormalizedKey::bare(NormalizedKeyCode::Tab),
        &mut executor,
        &mut runtime,
        &config,
    );
    assert!(runtime.task_due_dialog.as_ref().unwrap().remove_focused);
    let input_before_paste = runtime.task_due_dialog.as_ref().unwrap().input.clone();
    assert!(
        crate::app::runtime::input_dispatch::dialogs::dispatch_task_due_dialog_paste(
            "1999-01-01",
            &mut runtime,
        )
    );
    assert_eq!(
        runtime.task_due_dialog.as_ref().unwrap().input,
        input_before_paste
    );
    dispatch_due_dialog_key_through_root_priority(
        &NormalizedKey::new(NormalizedKeyCode::Tab, NormalizedModifiers::shift()),
        &mut executor,
        &mut runtime,
        &config,
    );
    assert!(!runtime.task_due_dialog.as_ref().unwrap().remove_focused);
    dispatch_due_dialog_key_through_root_priority(
        &NormalizedKey::bare(NormalizedKeyCode::Tab),
        &mut executor,
        &mut runtime,
        &config,
    );
    assert!(runtime.task_due_dialog.as_ref().unwrap().remove_focused);
    dispatch_due_dialog_key_through_root_priority(
        &NormalizedKey::bare(NormalizedKeyCode::Enter),
        &mut executor,
        &mut runtime,
        &config,
    );
    let removed_text = executor.document.get_block(&task).unwrap().text.to_string();
    assert!(!removed_text.contains("due::"));
    assert!(runtime.task_due_dialog.is_none());

    let history_without_due = executor.undo_stack_len();
    dispatch_actual_key_for_test(
        NormalizedKey::char('d'),
        &mut keymap,
        &mut executor,
        &mut runtime,
        &config,
    );
    dispatch_due_dialog_key_through_root_priority(
        &NormalizedKey::bare(NormalizedKeyCode::Tab),
        &mut executor,
        &mut runtime,
        &config,
    );
    dispatch_due_dialog_key_through_root_priority(
        &NormalizedKey::bare(NormalizedKeyCode::Enter),
        &mut executor,
        &mut runtime,
        &config,
    );
    assert!(runtime.task_due_dialog.is_some());
    assert!(crate::app::runtime::input_dispatch::dialogs::task_dialog_owns_mouse(&runtime));
    assert_eq!(executor.undo_stack_len(), history_without_due);
    dispatch_due_dialog_key_through_root_priority(
        &NormalizedKey::bare(NormalizedKeyCode::Escape),
        &mut executor,
        &mut runtime,
        &config,
    );

    executor.document.clear_all_dirty_flags();
    executor.document.get_block_mut(&task).unwrap().text =
        crate::core::text::TextBuffer::from_str("TODO changed\ndue:: 2026-11-08");
    dispatch_actual_key_for_test(
        NormalizedKey::char('d'),
        &mut keymap,
        &mut executor,
        &mut runtime,
        &config,
    );
    let undo_before = executor.undo_stack_len();
    assert_eq!(
        runtime.task_due_dialog.as_ref().unwrap().input,
        "2026-11-08"
    );
    executor.document.get_block_mut(&task).unwrap().text =
        crate::core::text::TextBuffer::from_str("TODO changed outside dialog\ndue:: 2026-11-09");
    dispatch_due_dialog_key_through_root_priority(
        &NormalizedKey::bare(NormalizedKeyCode::Enter),
        &mut executor,
        &mut runtime,
        &config,
    );
    assert!(runtime.task_due_dialog.is_some());
    assert_eq!(
        executor.document.get_block(&task).unwrap().text.to_string(),
        "TODO changed outside dialog\ndue:: 2026-11-09"
    );
    assert!(runtime.flash_message.is_some());
    assert_eq!(executor.undo_stack_len(), undo_before);
}

#[test]
fn due_dialog_confirm_preserves_linked_date_style() {
    use crate::core::commands::{Command, EditorMode};

    let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
    let page = PageKey::from_name("Linked due");
    executor
        .document
        .get_or_create_page(page.as_str().to_string());
    let task = executor
        .document
        .create_block_with_text("TODO linked\ndue:: [[2026-11-07]]");
    executor.document.add_root_block_to_page(&page, task);
    assert!(executor.execute(Command::OpenTasksOverview).success);
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(task),
        multi_block_selection: None,
        table_row_selection: None,
    });
    let mut keymap = Keymap::arrow_first();
    dispatch_actual_key_for_test(
        NormalizedKey::char('d'),
        &mut keymap,
        &mut executor,
        &mut runtime,
        &config,
    );
    assert!(runtime.task_due_dialog.as_ref().unwrap().linked);
    dispatch_due_dialog_key_through_root_priority(
        &NormalizedKey::bare(NormalizedKeyCode::End),
        &mut executor,
        &mut runtime,
        &config,
    );
    dispatch_due_dialog_key_through_root_priority(
        &NormalizedKey::bare(NormalizedKeyCode::Backspace),
        &mut executor,
        &mut runtime,
        &config,
    );
    dispatch_due_dialog_key_through_root_priority(
        &NormalizedKey::char('8'),
        &mut executor,
        &mut runtime,
        &config,
    );
    dispatch_due_dialog_key_through_root_priority(
        &NormalizedKey::bare(NormalizedKeyCode::Enter),
        &mut executor,
        &mut runtime,
        &config,
    );
    assert!(
        executor
            .document
            .get_block(&task)
            .unwrap()
            .text
            .to_string()
            .contains("due:: [[2026-11-08]]")
    );
}

#[test]
fn keyboard_stream_extension_uses_boundary_without_document_or_history_mutation() {
    use crate::app::runtime::state::{PreparedRowsInputs, PreparedRowsKey};
    use crate::core::commands::{CommandExecutor, EditorMode};
    use crate::core::cursor::Cursor;
    use crate::core::document::Document;
    use crate::ui::inline_images::InlineImageMachineKind;

    let dates = [
        chrono::NaiveDate::from_ymd_opt(2025, 12, 18).unwrap(),
        chrono::NaiveDate::from_ymd_opt(2025, 12, 19).unwrap(),
        chrono::NaiveDate::from_ymd_opt(2025, 12, 20).unwrap(),
    ];
    let mut document = Document::new();
    let mut blocks_by_date = Vec::new();
    for date in dates {
        let key = PageKey::from_name(&crate::core::journal::format_journal_filename(date));
        document.get_or_create_page(key.as_str().to_string());
        let text = format!("journal-{date}");
        let block = document.create_block_with_text(&text);
        assert!(document.add_root_block_to_page(&key, block));
        blocks_by_date.push(block);
    }
    let link_index = Rc::new(RefCell::new(LinkIndex::new()));
    let mut executor = CommandExecutor::with_document_and_cursor(
        document,
        Cursor::new(blocks_by_date[1], 0),
        Rc::clone(&link_index),
        1000,
    );
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(blocks_by_date[1], 0),
        char_selection: None,
    });
    executor.view_mode = ViewMode::JournalStream {
        anchor_date: dates[2],
        loaded_range: DateRange::new(dates[1], dates[2]),
    };
    assert!(matches!(
        executor.check_stream_extension(),
        Some(Command::ExtendStreamDownward)
    ));

    let mut config = AppConfig::load_from_path(Path::new(
        "/tmp/sinota-test-keyboard-stream-followup-nonexistent-config.toml",
    ));
    config.reload.enabled = false;
    let mut runtime =
        AppRuntimeState::new(&config, config.visual.clone(), Path::new("/tmp"), &executor);
    assert!(
        executor
            .execute(Command::OpenCurrentTargetInReferencePane)
            .success
    );
    for (pane_id, scroll_top) in [(PaneId::Primary, 17), (PaneId::Reference, 29)] {
        let mut pane = executor.pane_state.pane(pane_id).unwrap().clone();
        pane.state.scroll_top = scroll_top;
        assert!(executor.pane_state.set_pane(pane_id, pane));
    }
    let oldest_key = PageKey::from_name(&crate::core::journal::format_journal_filename(dates[1]));
    runtime.viewport.set_scroll_offset(17);
    assert!(runtime.page_search.open(&mut executor));
    assert!(runtime.page_search.insert_char('1', &mut executor));
    assert!(
        runtime
            .reference_pane_render
            .page_search
            .open(&mut executor)
    );
    assert!(
        runtime
            .reference_pane_render
            .page_search
            .insert_char('2', &mut executor)
    );
    runtime.viewport.set_focus(blocks_by_date[1]);
    runtime
        .reference_pane_render
        .viewport
        .set_focus(blocks_by_date[1]);
    runtime
        .viewport
        .cache_neighborhood(&oldest_key, vec![blocks_by_date[1]]);
    runtime
        .reference_pane_render
        .viewport
        .cache_neighborhood(&oldest_key, vec![blocks_by_date[1]]);
    assert!(
        runtime
            .reference_pane_render
            .viewport
            .has_cached_neighborhood()
    );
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
        inline_image_machine: InlineImageMachineKind::Disabled,
        inline_image_cell_size: None,
        inline_image_dimensions: &runtime.inline_image_dimension_cache,
    }));
    runtime.reference_pane_render.prepared_rows_key =
        Some(PreparedRowsKey::from_inputs(PreparedRowsInputs {
            view_target: executor.pane_state.reference().unwrap().target.clone(),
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
            inline_image_machine: InlineImageMachineKind::Disabled,
            inline_image_cell_size: None,
            inline_image_dimensions: &runtime.inline_image_dimension_cache,
        }));
    let active_prepared_rows_before = runtime.prepared_rows_key.clone().unwrap();
    let reference_prepared_rows_before = runtime
        .reference_pane_render
        .prepared_rows_key
        .clone()
        .unwrap();

    let document_pages_before = executor.document.pages().count();
    let active_query_before = runtime.page_search.query().to_string();
    let reference_query_before = runtime
        .reference_pane_render
        .page_search
        .query()
        .to_string();
    let active_matches_before = runtime.page_search.match_count();
    let reference_matches_before = runtime.reference_pane_render.page_search.match_count();
    let history_before = executor.navigation_history.clone();
    let reference_history_before = executor
        .pane_state
        .reference()
        .unwrap()
        .navigation_history
        .clone();

    let (outcome, should_render, _, _) = dispatch_key_action_for_test(
        KeyAction::Command(Command::Home),
        &mut executor,
        &mut runtime,
        &config,
    );

    assert!(matches!(outcome, CommandDispatchOutcome::Handled));
    assert!(should_render);
    assert!(matches!(
        executor.view_mode,
        ViewMode::JournalStream {
            ref loaded_range, ..
        } if loaded_range.start == dates[0]
    ));
    assert_eq!(executor.document.pages().count(), document_pages_before);
    assert_eq!(runtime.page_search.query(), active_query_before);
    assert_eq!(runtime.page_search.match_count(), active_matches_before);
    assert_eq!(
        runtime.reference_pane_render.page_search.query(),
        reference_query_before
    );
    assert_eq!(
        runtime.reference_pane_render.page_search.match_count(),
        reference_matches_before
    );
    assert!(!runtime.viewport.has_cached_neighborhood());
    assert!(
        runtime
            .reference_pane_render
            .viewport
            .has_cached_neighborhood()
    );
    assert!(runtime.prepared_rows_key.as_ref() == Some(&active_prepared_rows_before));
    assert!(
        runtime.reference_pane_render.prepared_rows_key.as_ref()
            == Some(&reference_prepared_rows_before)
    );
    assert!(
        active_prepared_rows_before
            != PreparedRowsKey::from_inputs(PreparedRowsInputs {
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
                inline_image_machine: InlineImageMachineKind::Disabled,
                inline_image_cell_size: None,
                inline_image_dimensions: &runtime.inline_image_dimension_cache,
            })
    );
    assert_eq!(runtime.viewport.scroll_offset(), 17);
    assert_eq!(executor.pane_state.primary().state.scroll_top, 17);
    assert_eq!(
        executor.pane_state.reference().unwrap().state.scroll_top,
        29
    );
    assert_eq!(executor.navigation_history, history_before);
    assert_eq!(
        executor.pane_state.reference().unwrap().navigation_history,
        reference_history_before
    );
}

fn dispatch_key_action_for_test(
    action: KeyAction,
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
    config: &AppConfig,
) -> (
    CommandDispatchOutcome,
    bool,
    QuickOpenState,
    CommandListState,
) {
    let mut keymap = Keymap::arrow_first();
    let mut quick_open = QuickOpenState::new(20);
    let mut command_list = CommandListState::new();
    let mut workspace_switcher = WorkspaceSwitcherState::new();
    let mut rename_page_dialog = RenamePageDialogState::new();
    let mut delete_page_dialog = DeletePageDialogState::new();
    let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
    let mut should_render = false;
    let outcome = dispatch_key_action(
        action,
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
        40,
        &mut should_render,
    );
    (outcome, should_render, quick_open, command_list)
}

fn dispatch_code_chooser_key_for_test(
    key: NormalizedKey,
    executor: &mut CommandExecutor,
    runtime: &mut AppRuntimeState,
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
    let outcome = dispatch_command_key_event(
        &key,
        &mut keymap,
        executor,
        runtime,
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
        40,
        &mut should_render,
    );
    assert!(matches!(outcome, CommandDispatchOutcome::Handled));
    assert!(should_render);
}

fn dispatch_actual_key_for_test(
    key: NormalizedKey,
    keymap: &mut Keymap,
    executor: &mut CommandExecutor,
    runtime: &mut AppRuntimeState,
    config: &AppConfig,
) {
    let mut quick_open = QuickOpenState::new(20);
    let mut command_list = CommandListState::new();
    let mut workspace_switcher = WorkspaceSwitcherState::new();
    let mut rename_page_dialog = RenamePageDialogState::new();
    let mut delete_page_dialog = DeletePageDialogState::new();
    let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
    let mut should_render = false;
    let outcome = dispatch_command_key_event(
        &key,
        keymap,
        executor,
        runtime,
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
        40,
        &mut should_render,
    );
    assert!(matches!(outcome, CommandDispatchOutcome::Handled));
}

#[test]
fn edit_arrow_dispatch_clears_selection_then_moves_and_preserves_document() {
    use crate::core::commands::EditorMode;
    use crate::core::cursor::Cursor;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
    let page = PageKey::from_name("Edit arrow selection dispatch");
    executor
        .document
        .get_or_create_page(page.as_str().to_string());
    let block = executor
        .document
        .create_block_with_text("alpha\nbeta\ngamma");
    executor.document.add_root_block_to_page(&page, block);
    executor.document.clear_all_dirty_flags();
    executor.view_mode = ViewMode::single_page(page);
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(block, 12),
        char_selection: None,
    });

    let original_text = executor
        .document
        .get_block(&block)
        .unwrap()
        .text
        .to_string();
    let undo_before = executor.undo_stack_len();
    let mut keymap = Keymap::arrow_first();
    dispatch_actual_key_for_test(
        NormalizedKey::from_crossterm(KeyEvent::new(KeyCode::Up, KeyModifiers::SHIFT)),
        &mut keymap,
        &mut executor,
        &mut runtime,
        &config,
    );
    assert!(matches!(
        executor.editor_mode(),
        EditorMode::Edit {
            char_selection: Some(_),
            ..
        }
    ));

    dispatch_actual_key_for_test(
        NormalizedKey::from_crossterm(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE)),
        &mut keymap,
        &mut executor,
        &mut runtime,
        &config,
    );
    assert!(matches!(
        executor.editor_mode(),
        EditorMode::Edit {
            cursor: Cursor { byte_offset: 1, .. },
            char_selection: None,
        }
    ));
    assert_eq!(
        executor
            .document
            .get_block(&block)
            .unwrap()
            .text
            .to_string(),
        original_text
    );
    assert_eq!(executor.undo_stack_len(), undo_before);

    // Clear a horizontal selection at the vertical navigation boundary without moving.
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(block, 1),
        char_selection: None,
    });
    dispatch_actual_key_for_test(
        NormalizedKey::from_crossterm(KeyEvent::new(KeyCode::Left, KeyModifiers::SHIFT)),
        &mut keymap,
        &mut executor,
        &mut runtime,
        &config,
    );
    assert!(matches!(
        executor.editor_mode(),
        EditorMode::Edit {
            char_selection: Some(_),
            ..
        }
    ));
    dispatch_actual_key_for_test(
        NormalizedKey::from_crossterm(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE)),
        &mut keymap,
        &mut executor,
        &mut runtime,
        &config,
    );
    assert!(matches!(
        executor.editor_mode(),
        EditorMode::Edit {
            cursor: Cursor { byte_offset: 0, .. },
            char_selection: None,
        }
    ));
    assert_eq!(
        executor
            .document
            .get_block(&block)
            .unwrap()
            .text
            .to_string(),
        original_text
    );
    assert_eq!(executor.undo_stack_len(), undo_before);
}

#[test]
fn edit_down_after_shift_selection_moves_to_adjacent_block() {
    use crate::core::commands::EditorMode;
    use crate::core::cursor::Cursor;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
    let page = PageKey::from_name("Edit arrow adjacent block dispatch");
    executor
        .document
        .get_or_create_page(page.as_str().to_string());
    let first = executor.document.create_block_with_text("first");
    let next = executor.document.create_block_with_text("next");
    executor.document.add_root_block_to_page(&page, first);
    executor.document.add_root_block_to_page(&page, next);
    executor.document.clear_all_dirty_flags();
    executor.view_mode = ViewMode::single_page(page);
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(first, 4),
        char_selection: None,
    });

    let original_text = executor
        .document
        .get_block(&first)
        .unwrap()
        .text
        .to_string();
    let undo_before = executor.undo_stack_len();
    let mut keymap = Keymap::arrow_first();
    dispatch_actual_key_for_test(
        NormalizedKey::from_crossterm(KeyEvent::new(KeyCode::Right, KeyModifiers::SHIFT)),
        &mut keymap,
        &mut executor,
        &mut runtime,
        &config,
    );
    assert!(matches!(
        executor.editor_mode(),
        EditorMode::Edit {
            char_selection: Some(_),
            ..
        }
    ));

    dispatch_actual_key_for_test(
        NormalizedKey::from_crossterm(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE)),
        &mut keymap,
        &mut executor,
        &mut runtime,
        &config,
    );
    assert!(matches!(
        executor.editor_mode(),
        EditorMode::Edit {
            cursor: Cursor {
                block_id,
                byte_offset: 4,
                ..
            },
            char_selection: None,
        } if block_id == next
    ));
    assert_eq!(
        executor
            .document
            .get_block(&first)
            .unwrap()
            .text
            .to_string(),
        original_text
    );
    assert_eq!(executor.undo_stack_len(), undo_before);
}

#[test]
fn actual_root_printable_keys_type_prefix_then_accept_or_escape() {
    for escape in [false, true] {
        let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
        let page = PageKey::from_name("default");
        let block = executor.document.add_property_block(&page, "").unwrap();
        let known_page = PageKey::from_name("Known");
        executor.document.get_or_create_page("Known".into());
        executor
            .document
            .add_property_block(&known_page, "status:: active");
        let link_index = executor.link_index().clone();
        link_index
            .borrow_mut()
            .rebuild_from_document(&executor.document);
        crate::core::commands::test_helpers::set_cursor(&mut executor, block, 0);
        let mut keymap = Keymap::arrow_first();
        let mut autocomplete_ui = crate::ui::autocomplete::PageLinkAutocompleteUiState::new();
        for ch in [':', ':', 's', 't', 'a'] {
            dispatch_crossterm_key_through_root_for_test(
                crossterm::event::KeyEvent::new(
                    crossterm::event::KeyCode::Char(ch),
                    crossterm::event::KeyModifiers::NONE,
                ),
                &mut keymap,
                &mut executor,
                &mut runtime,
                &mut autocomplete_ui,
                &config,
            );
        }
        assert_eq!(
            executor.document.get_block(&block).unwrap().text_content(),
            "::sta"
        );
        assert!(
            executor
                .property_autocomplete
                .as_ref()
                .is_some_and(|state| state.prefix && state.query == "sta")
        );

        let key = if escape {
            crossterm::event::KeyCode::Esc
        } else {
            crossterm::event::KeyCode::Enter
        };
        if !escape {
            dispatch_crossterm_key_through_root_for_test(
                crossterm::event::KeyEvent::new(
                    crossterm::event::KeyCode::Down,
                    crossterm::event::KeyModifiers::NONE,
                ),
                &mut keymap,
                &mut executor,
                &mut runtime,
                &mut autocomplete_ui,
                &config,
            );
        }
        dispatch_crossterm_key_through_root_for_test(
            crossterm::event::KeyEvent::new(key, crossterm::event::KeyModifiers::NONE),
            &mut keymap,
            &mut executor,
            &mut runtime,
            &mut autocomplete_ui,
            &config,
        );
        if escape {
            assert_eq!(
                executor.document.get_block(&block).unwrap().text_content(),
                "::sta"
            );
            assert!(executor.property_autocomplete.is_none());
            dispatch_actual_key_for_test(
                NormalizedKey::bare(NormalizedKeyCode::Char('u')),
                &mut keymap,
                &mut executor,
                &mut runtime,
                &config,
            );
            assert_eq!(
                executor.document.get_block(&block).unwrap().text_content(),
                "::stau"
            );
            assert!(executor.property_autocomplete.is_none());
        } else {
            assert_eq!(
                executor.document.get_block(&block).unwrap().text_content(),
                "status:: "
            );
            assert!(executor.property_autocomplete.is_none());
        }
    }
}

#[test]
fn root_keys_complete_task_due_and_priority_values_and_refresh_projection_after_history_and_reload()
{
    let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
    let page = PageKey::from_name("Task property root route");
    executor
        .document
        .get_or_create_page(page.as_str().to_owned());
    let seed = executor
        .document
        .create_block_with_text("TODO Seed\ndue:: 2027-01-01\npriority:: low");
    let task = executor.document.create_block_with_text("TODO Task\n");
    executor.document.add_root_block_to_page(&page, seed);
    executor.document.add_root_block_to_page(&page, task);
    executor.view_mode = crate::core::view_mode::ViewMode::single_page(page.clone());
    crate::core::commands::test_helpers::set_cursor(&mut executor, task, "TODO Task\n".len());
    let initial_projection = executor.collect_tasks_overview_projection();
    fn task_row(
        rows: &[crate::core::view_mode::TasksOverviewProjectionRow],
        task: crate::core::document::BlockId,
    ) -> &crate::core::view_mode::TasksOverviewProjectionRow {
        rows.iter()
            .find(|row| row.source_block_id() == Some(task))
            .expect("task is projected")
    }
    assert!(
        matches!(task_row(&initial_projection, task), crate::core::view_mode::TasksOverviewProjectionRow::Task { metadata, .. } if metadata.due_date.is_none())
    );

    let mut keymap = Keymap::arrow_first();
    let mut ui = crate::ui::autocomplete::PageLinkAutocompleteUiState::new();
    let dispatch = |key: crossterm::event::KeyEvent,
                    keymap: &mut Keymap,
                    executor: &mut _,
                    runtime: &mut _,
                    ui: &mut _,
                    config: &AppConfig| {
        dispatch_crossterm_key_through_root_for_test(key, keymap, executor, runtime, ui, config);
    };
    for ch in "::due".chars() {
        dispatch(
            crossterm::event::KeyEvent::new(
                crossterm::event::KeyCode::Char(ch),
                crossterm::event::KeyModifiers::NONE,
            ),
            &mut keymap,
            &mut executor,
            &mut runtime,
            &mut ui,
            &config,
        );
    }
    assert_eq!(
        executor
            .content_block_key_autocomplete
            .as_ref()
            .unwrap()
            .query,
        "due"
    );
    assert!(
        crate::core::autocomplete::content_block_key_suggestions_from_pool(
            &executor
                .content_block_key_autocomplete
                .as_ref()
                .unwrap()
                .key_pool,
            "due",
            false,
            true,
        )
        .contains(&"due".to_owned())
    );
    dispatch(
        crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::Enter,
            crossterm::event::KeyModifiers::NONE,
        ),
        &mut keymap,
        &mut executor,
        &mut runtime,
        &mut ui,
        &config,
    );
    assert_eq!(
        executor.document.get_block(&task).unwrap().text_content(),
        "TODO Task\ndue:: "
    );
    let key_only = executor.collect_tasks_overview_projection();
    assert!(
        matches!(task_row(&key_only, task), crate::core::view_mode::TasksOverviewProjectionRow::Task { metadata, .. } if metadata.due_date.is_none())
    );
    for ch in "2027-01-03".chars() {
        dispatch(
            crossterm::event::KeyEvent::new(
                crossterm::event::KeyCode::Char(ch),
                crossterm::event::KeyModifiers::NONE,
            ),
            &mut keymap,
            &mut executor,
            &mut runtime,
            &mut ui,
            &config,
        );
    }
    dispatch(
        crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::Enter,
            crossterm::event::KeyModifiers::SHIFT,
        ),
        &mut keymap,
        &mut executor,
        &mut runtime,
        &mut ui,
        &config,
    );
    for ch in "::pri".chars() {
        dispatch(
            crossterm::event::KeyEvent::new(
                crossterm::event::KeyCode::Char(ch),
                crossterm::event::KeyModifiers::NONE,
            ),
            &mut keymap,
            &mut executor,
            &mut runtime,
            &mut ui,
            &config,
        );
    }
    assert_eq!(
        executor
            .content_block_key_autocomplete
            .as_ref()
            .unwrap()
            .query,
        "pri"
    );
    dispatch(
        crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::Enter,
            crossterm::event::KeyModifiers::NONE,
        ),
        &mut keymap,
        &mut executor,
        &mut runtime,
        &mut ui,
        &config,
    );
    for ch in "high".chars() {
        dispatch(
            crossterm::event::KeyEvent::new(
                crossterm::event::KeyCode::Char(ch),
                crossterm::event::KeyModifiers::NONE,
            ),
            &mut keymap,
            &mut executor,
            &mut runtime,
            &mut ui,
            &config,
        );
    }
    assert_eq!(
        executor.document.get_block(&task).unwrap().text_content(),
        "TODO Task\ndue:: 2027-01-03\npriority:: high"
    );
    let completed = executor.collect_tasks_overview_projection();
    assert!(
        matches!(task_row(&completed, task), crate::core::view_mode::TasksOverviewProjectionRow::Task { metadata, .. } if metadata.due_date == chrono::NaiveDate::from_ymd_opt(2027, 1, 3) && metadata.priority == Some(crate::core::format::TaskPriority::High))
    );
    let undo_before = executor.undo_stack_len();
    assert!(executor.document.get_page(&page).unwrap().dirty);
    let workspace = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(workspace.path().join(&config.persistence.pages_directory)).unwrap();
    crate::core::persistence::save_page(&mut executor.document, &page, workspace.path(), &config)
        .unwrap();
    let page_filename = crate::core::persistence::page_filename(page.as_str());
    let markdown = std::fs::read_to_string(
        workspace
            .path()
            .join(&config.persistence.pages_directory)
            .join(page_filename),
    )
    .unwrap();
    assert_eq!(
        markdown,
        crate::core::document::LineEnding::platform_native().apply(
            "- TODO Seed\n  due:: 2027-01-01\n  priority:: low\n- TODO Task\n  due:: 2027-01-03\n  priority:: high\n"
        )
    );
    assert_eq!(
        executor.undo_stack_len(),
        undo_before,
        "saving must not alter undo history"
    );
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(
        executor.document.get_block(&task).unwrap().text_content(),
        "TODO Task\ndue:: 2027-01-03\npriority:: "
    );
    let undone = executor.collect_tasks_overview_projection();
    assert!(
        matches!(task_row(&undone, task), crate::core::view_mode::TasksOverviewProjectionRow::Task { metadata, .. } if metadata.due_date == chrono::NaiveDate::from_ymd_opt(2027, 1, 3) && metadata.priority != Some(crate::core::format::TaskPriority::High))
    );
    assert!(executor.execute(Command::Redo).success);
    assert_eq!(
        executor.document.get_block(&task).unwrap().text_content(),
        "TODO Task\ndue:: 2027-01-03\npriority:: high"
    );
    let redone = executor.collect_tasks_overview_projection();
    assert!(
        matches!(task_row(&redone, task), crate::core::view_mode::TasksOverviewProjectionRow::Task { metadata, .. } if metadata.due_date == chrono::NaiveDate::from_ymd_opt(2027, 1, 3) && metadata.priority == Some(crate::core::format::TaskPriority::High))
    );
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(
        executor.document.get_block(&task).unwrap().text_content(),
        "TODO Task\ndue:: 2027-01-03\npriority:: "
    );
    let undone_again = executor.collect_tasks_overview_projection();
    assert!(
        matches!(task_row(&undone_again, task), crate::core::view_mode::TasksOverviewProjectionRow::Task { metadata, .. } if metadata.due_date == chrono::NaiveDate::from_ymd_opt(2027, 1, 3) && metadata.priority != Some(crate::core::format::TaskPriority::High))
    );
    let reloaded = crate::core::persistence::load_document(workspace.path(), &config).unwrap();
    let loaded_page = reloaded.get_page(&page).expect("saved page reloads");
    assert_eq!(
        loaded_page.root_blocks.len(),
        2,
        "seed and edited task appear once each"
    );
    let ordered_sources = loaded_page
        .root_blocks
        .iter()
        .map(|id| reloaded.get_block(id).unwrap().text_content())
        .collect::<Vec<_>>();
    assert_eq!(
        ordered_sources,
        [
            "TODO Seed\ndue:: 2027-01-01\npriority:: low",
            "TODO Task\ndue:: 2027-01-03\npriority:: high"
        ]
    );
    let loaded_task = reloaded
        .blocks()
        .find(|block| block.text_content().starts_with("TODO Task"))
        .unwrap()
        .id;
    let loaded_row = crate::core::commands::CommandExecutor::with_document_and_cursor(
        reloaded,
        crate::core::cursor::Cursor::new(loaded_task, 0),
        std::rc::Rc::new(std::cell::RefCell::new(crate::core::index::LinkIndex::new())),
        1000,
    )
    .collect_tasks_overview_projection();
    assert!(
        matches!(loaded_row.iter().find(|row| row.source_block_id() == Some(loaded_task)).unwrap(), crate::core::view_mode::TasksOverviewProjectionRow::Task { metadata, .. } if metadata.due_date == chrono::NaiveDate::from_ymd_opt(2027, 1, 3) && metadata.priority == Some(crate::core::format::TaskPriority::High))
    );
}

#[test]
fn root_keys_complete_first_line_template_and_refresh_membership_after_undo_redo_reload() {
    let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
    let page = PageKey::from_name("Template root route");
    executor
        .document
        .get_or_create_page(page.as_str().to_owned());
    let source = executor
        .document
        .create_block_with_text("template:: Existing");
    let container = executor.document.create_block_with_text("");
    let child = executor
        .document
        .create_block_with_text("[[Alice]] #Meeting");
    executor.document.add_root_block_to_page(&page, source);
    executor.document.add_root_block_to_page(&page, container);
    executor.document.set_parent(&child, Some(container));
    executor.document.get_or_create_page("Alice".into());
    executor.view_mode = crate::core::view_mode::ViewMode::single_page(page.clone());
    let index = executor.link_index().clone();
    index.borrow_mut().rebuild_from_document(&executor.document);
    crate::core::commands::test_helpers::set_cursor(&mut executor, container, 0);
    let mut keymap = Keymap::arrow_first();
    let mut ui = crate::ui::autocomplete::PageLinkAutocompleteUiState::new();

    for ch in "::tem".chars() {
        dispatch_crossterm_key_through_root_for_test(
            crossterm::event::KeyEvent::new(
                crossterm::event::KeyCode::Char(ch),
                crossterm::event::KeyModifiers::NONE,
            ),
            &mut keymap,
            &mut executor,
            &mut runtime,
            &mut ui,
            &config,
        );
        let text = executor
            .document
            .get_block(&container)
            .unwrap()
            .text_content();
        if let Some(query) = text.strip_prefix("::") {
            let state = executor
                .content_block_key_autocomplete
                .as_ref()
                .unwrap_or_else(|| {
                    panic!(
                        "after typed {ch:?}: text={text:?}, editor_mode={:?}",
                        executor.editor_mode()
                    )
                });
            assert_eq!(state.query, query);
        } else {
            assert_eq!(text, ":");
            assert!(executor.content_block_key_autocomplete.is_none());
        }
    }
    let state = executor.content_block_key_autocomplete.as_ref().unwrap();
    assert_eq!(state.query, "tem");
    assert_eq!(
        crate::core::autocomplete::content_block_key_suggestions_from_pool(
            &state.key_pool,
            &state.query,
            true,
            false,
        ),
        ["template"]
    );
    dispatch_crossterm_key_through_root_for_test(
        crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::Enter,
            crossterm::event::KeyModifiers::NONE,
        ),
        &mut keymap,
        &mut executor,
        &mut runtime,
        &mut ui,
        &config,
    );
    assert_eq!(
        executor
            .document
            .get_block(&container)
            .unwrap()
            .text_content(),
        "template:: "
    );
    for ch in "Weekly".chars() {
        dispatch_crossterm_key_through_root_for_test(
            crossterm::event::KeyEvent::new(
                crossterm::event::KeyCode::Char(ch),
                crossterm::event::KeyModifiers::NONE,
            ),
            &mut keymap,
            &mut executor,
            &mut runtime,
            &mut ui,
            &config,
        );
    }
    assert_eq!(
        executor
            .document
            .get_block(&container)
            .unwrap()
            .text_content(),
        "template:: Weekly"
    );
    assert!(
        crate::core::templates::discover_templates(&executor.document)
            .iter()
            .any(|template| template.container == container)
    );
    assert!(index.borrow().blocks_by_tag("meeting").is_empty());

    let workspace = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(workspace.path().join("pages")).unwrap();
    crate::core::persistence::save_page(&mut executor.document, &page, workspace.path(), &config)
        .unwrap();
    assert!(executor.execute(Command::Undo).success);
    assert!(
        !crate::core::templates::discover_templates(&executor.document)
            .iter()
            .any(|template| template.container == container)
    );
    assert_eq!(index.borrow().blocks_by_tag("meeting"), vec![child]);
    assert!(executor.execute(Command::Redo).success);
    assert!(
        crate::core::templates::discover_templates(&executor.document)
            .iter()
            .any(|template| template.container == container)
    );
    let reloaded = crate::core::persistence::load_document(workspace.path(), &config).unwrap();
    assert!(
        crate::core::templates::discover_templates(&reloaded)
            .iter()
            .any(|template| template.reference.name == "Weekly")
    );
}

#[test]
fn content_property_completion_uses_crossterm_root_route_and_does_not_split() {
    let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
    let page = PageKey::from_name("default");
    let source = executor
        .document
        .create_block_with_text("Source\nstatus:: active");
    executor.document.add_root_block_to_page(&page, source);
    let target = executor
        .document
        .create_block_with_text("Unicode: café\n\ntail");
    executor.document.add_root_block_to_page(&page, target);
    crate::core::commands::test_helpers::set_cursor(&mut executor, target, "Unicode: café\n".len());
    let link_index = executor.link_index().clone();
    link_index
        .borrow_mut()
        .rebuild_from_document(&executor.document);
    let mut keymap = Keymap::arrow_first();
    let mut autocomplete_ui = crate::ui::autocomplete::PageLinkAutocompleteUiState::new();
    for ch in "::sta".chars() {
        dispatch_crossterm_key_through_root_for_test(
            crossterm::event::KeyEvent::new(
                crossterm::event::KeyCode::Char(ch),
                crossterm::event::KeyModifiers::NONE,
            ),
            &mut keymap,
            &mut executor,
            &mut runtime,
            &mut autocomplete_ui,
            &config,
        );
    }
    assert_eq!(
        executor.document.get_block(&target).unwrap().text_content(),
        "Unicode: café\n::sta\ntail"
    );
    assert!(executor.content_block_key_autocomplete.is_some());
    for code in [
        crossterm::event::KeyCode::Down,
        crossterm::event::KeyCode::Up,
        crossterm::event::KeyCode::Enter,
    ] {
        dispatch_crossterm_key_through_root_for_test(
            crossterm::event::KeyEvent::new(code, crossterm::event::KeyModifiers::NONE),
            &mut keymap,
            &mut executor,
            &mut runtime,
            &mut autocomplete_ui,
            &config,
        );
    }
    let text = executor.document.get_block(&target).unwrap().text_content();
    assert_eq!(text, "Unicode: café\nstatus:: \ntail");
    let editor_mode = executor.editor_mode();
    let cursor = editor_mode.cursor().unwrap();
    assert_eq!(cursor.block_id, target);
    assert_eq!(cursor.byte_offset, "Unicode: café\nstatus:: ".len());
    assert_eq!(
        executor.document.get_page(&page).unwrap().root_blocks.len(),
        3
    );
}

#[test]
fn start_task_tracking_physical_sequence_mutates_source_through_root_command_route() {
    let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
    let page = PageKey::from_name("default");
    let task = executor.document.create_block_with_text("TODO Draft plan");
    executor.document.add_root_block_to_page(&page, task);
    crate::core::commands::test_helpers::set_cursor(&mut executor, task, 4);
    let original = executor.document.get_block(&task).unwrap().text_content();
    let mut keymap = Keymap::arrow_first();
    let mut autocomplete_ui = crate::ui::autocomplete::PageLinkAutocompleteUiState::new();

    for (code, modifiers) in [
        (
            crossterm::event::KeyCode::Char('k'),
            crossterm::event::KeyModifiers::CONTROL,
        ),
        (
            crossterm::event::KeyCode::Char('z'),
            crossterm::event::KeyModifiers::NONE,
        ),
        (
            crossterm::event::KeyCode::Char('s'),
            crossterm::event::KeyModifiers::NONE,
        ),
    ] {
        dispatch_crossterm_key_through_root_for_test(
            crossterm::event::KeyEvent::new(code, modifiers),
            &mut keymap,
            &mut executor,
            &mut runtime,
            &mut autocomplete_ui,
            &config,
        );
    }

    let updated = executor.document.get_block(&task).unwrap().text_content();
    assert!(
        updated.starts_with("DOING Draft plan\ntime:: "),
        "{updated:?}"
    );
    assert!(
        updated
            .lines()
            .nth(1)
            .is_some_and(|line| line.starts_with("time:: "))
    );
    assert!(executor.can_undo());
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(
        executor.document.get_block(&task).unwrap().text_content(),
        original
    );
}

#[test]
fn pause_and_finish_tracking_physical_sequences_mutate_source_and_undo() {
    let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
    let page = PageKey::from_name("default");
    let task = executor
        .document
        .create_block_with_text("DOING Draft plan\ntime:: 2020-01-01T09:00:00+00:00");
    executor.document.add_root_block_to_page(&page, task);
    crate::core::commands::test_helpers::set_cursor(&mut executor, task, 5);
    let original = executor.document.get_block(&task).unwrap().text_content();
    let mut keymap = Keymap::arrow_first();
    let mut autocomplete_ui = crate::ui::autocomplete::PageLinkAutocompleteUiState::new();

    for (code, modifiers) in [
        (
            crossterm::event::KeyCode::Char('k'),
            crossterm::event::KeyModifiers::CONTROL,
        ),
        (
            crossterm::event::KeyCode::Char('z'),
            crossterm::event::KeyModifiers::NONE,
        ),
        (
            crossterm::event::KeyCode::Char('p'),
            crossterm::event::KeyModifiers::NONE,
        ),
    ] {
        dispatch_crossterm_key_through_root_for_test(
            crossterm::event::KeyEvent::new(code, modifiers),
            &mut keymap,
            &mut executor,
            &mut runtime,
            &mut autocomplete_ui,
            &config,
        );
    }
    let paused = executor.document.get_block(&task).unwrap().text_content();
    assert!(
        paused.starts_with("DOING Draft plan\ntime:: "),
        "{paused:?}"
    );
    assert!(
        paused
            .lines()
            .nth(1)
            .is_some_and(|line| line.contains(" / "))
    );
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(
        executor.document.get_block(&task).unwrap().text_content(),
        original
    );

    executor.document.get_block_mut(&task).unwrap().text =
        crate::core::text::TextBuffer::from_str(&paused);
    crate::core::commands::test_helpers::set_cursor(&mut executor, task, 5);
    for (code, modifiers) in [
        (
            crossterm::event::KeyCode::Char('k'),
            crossterm::event::KeyModifiers::CONTROL,
        ),
        (
            crossterm::event::KeyCode::Char('z'),
            crossterm::event::KeyModifiers::NONE,
        ),
        (
            crossterm::event::KeyCode::Char('e'),
            crossterm::event::KeyModifiers::NONE,
        ),
    ] {
        dispatch_crossterm_key_through_root_for_test(
            crossterm::event::KeyEvent::new(code, modifiers),
            &mut keymap,
            &mut executor,
            &mut runtime,
            &mut autocomplete_ui,
            &config,
        );
    }
    let finished = executor.document.get_block(&task).unwrap().text_content();
    assert!(
        finished.starts_with("DONE Draft plan\ntime:: "),
        "{finished:?}"
    );
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(
        executor.document.get_block(&task).unwrap().text_content(),
        paused
    );
}

#[test]
fn cockpit_tracking_physical_sequences_mutate_selected_source_and_undo() {
    let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
    let page = PageKey::from_name("default");
    let task = executor
        .document
        .create_block_with_text("TODO Cockpit task");
    executor.document.add_root_block_to_page(&page, task);
    assert!(executor.execute(Command::OpenTasksOverview).success);
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(task),
        multi_block_selection: None,
        table_row_selection: None,
    });
    let original = executor.document.get_block(&task).unwrap().text_content();
    let mut keymap = Keymap::arrow_first();
    let mut autocomplete_ui = crate::ui::autocomplete::PageLinkAutocompleteUiState::new();

    for (code, modifiers) in [
        (
            crossterm::event::KeyCode::Char('k'),
            crossterm::event::KeyModifiers::CONTROL,
        ),
        (
            crossterm::event::KeyCode::Char('z'),
            crossterm::event::KeyModifiers::NONE,
        ),
        (
            crossterm::event::KeyCode::Char('s'),
            crossterm::event::KeyModifiers::NONE,
        ),
    ] {
        dispatch_crossterm_key_through_root_for_test(
            crossterm::event::KeyEvent::new(code, modifiers),
            &mut keymap,
            &mut executor,
            &mut runtime,
            &mut autocomplete_ui,
            &config,
        );
    }
    let started = executor.document.get_block(&task).unwrap().text_content();
    assert!(
        started.starts_with("DOING Cockpit task\ntime:: "),
        "{started:?}"
    );
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(
        executor.document.get_block(&task).unwrap().text_content(),
        original
    );

    executor.document.get_block_mut(&task).unwrap().text = crate::core::text::TextBuffer::from_str(
        "DOING Cockpit task\ntime:: 2020-01-01T09:00:00+00:00",
    );
    for (code, modifiers) in [
        (
            crossterm::event::KeyCode::Char('k'),
            crossterm::event::KeyModifiers::CONTROL,
        ),
        (
            crossterm::event::KeyCode::Char('z'),
            crossterm::event::KeyModifiers::NONE,
        ),
        (
            crossterm::event::KeyCode::Char('p'),
            crossterm::event::KeyModifiers::NONE,
        ),
    ] {
        dispatch_crossterm_key_through_root_for_test(
            crossterm::event::KeyEvent::new(code, modifiers),
            &mut keymap,
            &mut executor,
            &mut runtime,
            &mut autocomplete_ui,
            &config,
        );
    }
    let paused = executor.document.get_block(&task).unwrap().text_content();
    assert!(
        paused.starts_with("DOING Cockpit task\ntime:: "),
        "{paused:?}"
    );
    assert!(
        paused
            .lines()
            .nth(1)
            .is_some_and(|line| line.contains(" / "))
    );
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(
        executor.document.get_block(&task).unwrap().text_content(),
        "DOING Cockpit task\ntime:: 2020-01-01T09:00:00+00:00"
    );

    executor.document.get_block_mut(&task).unwrap().text =
        crate::core::text::TextBuffer::from_str(&paused);
    for (code, modifiers) in [
        (
            crossterm::event::KeyCode::Char('k'),
            crossterm::event::KeyModifiers::CONTROL,
        ),
        (
            crossterm::event::KeyCode::Char('z'),
            crossterm::event::KeyModifiers::NONE,
        ),
        (
            crossterm::event::KeyCode::Char('e'),
            crossterm::event::KeyModifiers::NONE,
        ),
    ] {
        dispatch_crossterm_key_through_root_for_test(
            crossterm::event::KeyEvent::new(code, modifiers),
            &mut keymap,
            &mut executor,
            &mut runtime,
            &mut autocomplete_ui,
            &config,
        );
    }
    let finished = executor.document.get_block(&task).unwrap().text_content();
    assert!(
        finished.starts_with("DONE Cockpit task\ntime:: "),
        "{finished:?}"
    );
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(
        executor.document.get_block(&task).unwrap().text_content(),
        paused
    );
}

#[test]
fn cockpit_tracking_shortcut_rejects_invalid_and_unselected_rows_without_mutation() {
    let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
    let page = PageKey::from_name("default");
    let task = executor
        .document
        .create_block_with_text("DOING Invalid tracking\ntime:: malformed");
    executor.document.add_root_block_to_page(&page, task);
    assert!(executor.execute(Command::OpenTasksOverview).success);
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(task),
        multi_block_selection: None,
        table_row_selection: None,
    });
    let original = executor.document.get_block(&task).unwrap().text_content();
    let undo_before = executor.undo_stack_len();
    let mut keymap = Keymap::arrow_first();
    let mut autocomplete_ui = crate::ui::autocomplete::PageLinkAutocompleteUiState::new();
    let start_sequence = [
        (
            crossterm::event::KeyCode::Char('k'),
            crossterm::event::KeyModifiers::CONTROL,
        ),
        (
            crossterm::event::KeyCode::Char('z'),
            crossterm::event::KeyModifiers::NONE,
        ),
        (
            crossterm::event::KeyCode::Char('s'),
            crossterm::event::KeyModifiers::NONE,
        ),
    ];
    for (code, modifiers) in start_sequence {
        dispatch_crossterm_key_through_root_for_test(
            crossterm::event::KeyEvent::new(code, modifiers),
            &mut keymap,
            &mut executor,
            &mut runtime,
            &mut autocomplete_ui,
            &config,
        );
    }
    assert_eq!(
        executor.document.get_block(&task).unwrap().text_content(),
        original
    );
    assert_eq!(executor.undo_stack_len(), undo_before);

    runtime.flash_message = None;
    executor.set_editor_mode(EditorMode::Select {
        selected_block: None,
        multi_block_selection: None,
        table_row_selection: None,
    });
    for (code, modifiers) in start_sequence {
        dispatch_crossterm_key_through_root_for_test(
            crossterm::event::KeyEvent::new(code, modifiers),
            &mut keymap,
            &mut executor,
            &mut runtime,
            &mut autocomplete_ui,
            &config,
        );
    }
    assert_eq!(
        executor.document.get_block(&task).unwrap().text_content(),
        original
    );
    assert_eq!(executor.undo_stack_len(), undo_before);
    assert_ne!(
        runtime.flash_message.as_deref(),
        Some(
            rust_i18n::t!("time_tracking.invalid_entries")
                .to_string()
                .as_str()
        )
    );

    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(task),
        multi_block_selection: None,
        table_row_selection: None,
    });
    for (code, modifiers) in start_sequence.into_iter().take(2) {
        dispatch_crossterm_key_through_root_for_test(
            crossterm::event::KeyEvent::new(code, modifiers),
            &mut keymap,
            &mut executor,
            &mut runtime,
            &mut autocomplete_ui,
            &config,
        );
    }
    executor.set_editor_mode(EditorMode::Select {
        selected_block: None,
        multi_block_selection: None,
        table_row_selection: None,
    });
    dispatch_crossterm_key_through_root_for_test(
        crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::Char('s'),
            crossterm::event::KeyModifiers::NONE,
        ),
        &mut keymap,
        &mut executor,
        &mut runtime,
        &mut autocomplete_ui,
        &config,
    );
    assert_eq!(
        executor.document.get_block(&task).unwrap().text_content(),
        original
    );
    assert_eq!(executor.undo_stack_len(), undo_before);
}

#[test]
fn invalid_doing_status_cycle_shows_repair_feedback_through_runtime_input() {
    let expected = rust_i18n::t!("time_tracking.invalid_entries").to_string();
    let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
    let page = PageKey::from_name("default");
    let task = executor
        .document
        .create_block_with_text("DOING Invalid status cycle\ntime:: malformed");
    executor.document.add_root_block_to_page(&page, task);
    crate::core::commands::test_helpers::set_selected_block(&mut executor, Some(task));
    let original = executor.document.get_block(&task).unwrap().text_content();
    let undo_before = executor.undo_stack_len();
    let mut keymap = Keymap::arrow_first();
    let mut autocomplete_ui = crate::ui::autocomplete::PageLinkAutocompleteUiState::new();

    dispatch_crossterm_key_through_root_for_test(
        crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::Char('t'),
            crossterm::event::KeyModifiers::CONTROL,
        ),
        &mut keymap,
        &mut executor,
        &mut runtime,
        &mut autocomplete_ui,
        &config,
    );

    assert_eq!(runtime.flash_message.as_deref(), Some(expected.as_str()));
    assert!(runtime.flash_pending_clear);
    assert_eq!(
        executor.document.get_block(&task).unwrap().text_content(),
        original
    );
    assert_eq!(executor.undo_stack_len(), undo_before);

    runtime.flash_message = None;
    runtime.flash_pending_clear = false;
    executor.document.get_block_mut(&task).unwrap().text =
        crate::core::text::TextBuffer::from_str("TODO Allowed cycle\ntime:: malformed");
    let allowed_revision = executor.document.get_block(&task).unwrap().revision;
    dispatch_crossterm_key_through_root_for_test(
        crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::Char('t'),
            crossterm::event::KeyModifiers::CONTROL,
        ),
        &mut keymap,
        &mut executor,
        &mut runtime,
        &mut autocomplete_ui,
        &config,
    );
    assert!(runtime.flash_message.is_none());
    assert_eq!(
        executor.document.get_block(&task).unwrap().text_content(),
        "DOING Allowed cycle\ntime:: malformed"
    );
    assert!(executor.document.get_block(&task).unwrap().revision > allowed_revision);
}

#[test]
fn invalid_tracking_shortcuts_show_repair_feedback_without_mutation() {
    let actions = ['s', 'p', 'e'];
    let expected = rust_i18n::t!("time_tracking.invalid_entries").to_string();

    for final_key in actions {
        let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
        let page = PageKey::from_name("default");
        let task = executor
            .document
            .create_block_with_text("DOING Invalid tracking\ntime:: malformed");
        executor.document.add_root_block_to_page(&page, task);
        crate::core::commands::test_helpers::set_cursor(&mut executor, task, 0);
        let original = executor.document.get_block(&task).unwrap().text_content();
        let undo_before = executor.undo_stack_len();
        let mut keymap = Keymap::arrow_first();
        let mut autocomplete_ui = crate::ui::autocomplete::PageLinkAutocompleteUiState::new();
        for (code, modifiers) in [
            (
                crossterm::event::KeyCode::Char('k'),
                crossterm::event::KeyModifiers::CONTROL,
            ),
            (
                crossterm::event::KeyCode::Char('z'),
                crossterm::event::KeyModifiers::NONE,
            ),
            (
                crossterm::event::KeyCode::Char(final_key),
                crossterm::event::KeyModifiers::NONE,
            ),
        ] {
            dispatch_crossterm_key_through_root_for_test(
                crossterm::event::KeyEvent::new(code, modifiers),
                &mut keymap,
                &mut executor,
                &mut runtime,
                &mut autocomplete_ui,
                &config,
            );
        }
        assert_eq!(runtime.flash_message.as_deref(), Some(expected.as_str()));
        assert_eq!(
            executor.document.get_block(&task).unwrap().text_content(),
            original
        );
        assert_eq!(executor.undo_stack_len(), undo_before);
    }

    for final_key in actions {
        let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
        let page = PageKey::from_name("default");
        let task = executor
            .document
            .create_block_with_text("DOING Invalid tracking\ntime:: malformed");
        executor.document.add_root_block_to_page(&page, task);
        assert!(executor.execute(Command::OpenTasksOverview).success);
        executor.set_editor_mode(EditorMode::Select {
            selected_block: Some(task),
            multi_block_selection: None,
            table_row_selection: None,
        });
        let original = executor.document.get_block(&task).unwrap().text_content();
        let undo_before = executor.undo_stack_len();
        let mut keymap = Keymap::arrow_first();
        let mut autocomplete_ui = crate::ui::autocomplete::PageLinkAutocompleteUiState::new();
        for (code, modifiers) in [
            (
                crossterm::event::KeyCode::Char('k'),
                crossterm::event::KeyModifiers::CONTROL,
            ),
            (
                crossterm::event::KeyCode::Char('z'),
                crossterm::event::KeyModifiers::NONE,
            ),
            (
                crossterm::event::KeyCode::Char(final_key),
                crossterm::event::KeyModifiers::NONE,
            ),
        ] {
            dispatch_crossterm_key_through_root_for_test(
                crossterm::event::KeyEvent::new(code, modifiers),
                &mut keymap,
                &mut executor,
                &mut runtime,
                &mut autocomplete_ui,
                &config,
            );
        }
        assert_eq!(runtime.flash_message.as_deref(), Some(expected.as_str()));
        assert_eq!(
            executor.document.get_block(&task).unwrap().text_content(),
            original
        );
        assert_eq!(executor.undo_stack_len(), undo_before);
    }
}

#[test]
fn tracking_core_clock_race_shows_repair_feedback_without_mutation() {
    let actions = [
        ('p', Command::PauseTaskTracking),
        ('e', Command::FinishTaskTracking),
    ];
    let expected = rust_i18n::t!("time_tracking.invalid_entries").to_string();

    for (final_key, command) in actions {
        let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
        let page = PageKey::from_name("default");
        let live_now = chrono::Utc::now();
        let whole_second_open_start = live_now - chrono::Duration::seconds(2);
        let task_text = format!(
            "DOING Clock race {command:?}\ntime:: {}+00:00",
            whole_second_open_start.format("%Y-%m-%dT%H:%M:%S")
        );
        let task = executor.document.create_block_with_text(&task_text);
        executor.document.add_root_block_to_page(&page, task);
        crate::core::commands::test_helpers::set_cursor(&mut executor, task, 0);
        executor.set_clock_for_tests(
            tracking_core_clock_before_open_interval,
            chrono::FixedOffset::east_opt(0).unwrap(),
        );
        let original = executor.document.get_block(&task).unwrap().text_content();
        let undo_before = executor.undo_stack_len();
        let mut keymap = Keymap::arrow_first();
        let mut autocomplete_ui = crate::ui::autocomplete::PageLinkAutocompleteUiState::new();
        for (code, modifiers) in [
            (
                crossterm::event::KeyCode::Char('k'),
                crossterm::event::KeyModifiers::CONTROL,
            ),
            (
                crossterm::event::KeyCode::Char('z'),
                crossterm::event::KeyModifiers::NONE,
            ),
        ] {
            dispatch_crossterm_key_through_root_for_test(
                crossterm::event::KeyEvent::new(code, modifiers),
                &mut keymap,
                &mut executor,
                &mut runtime,
                &mut autocomplete_ui,
                &config,
            );
        }

        let action = KeyAction::Command(command.clone());
        assert!(matches!(
            crate::app::main_loop_helpers::evaluate_focused_registry_action_for_dispatch(
                &action,
                &executor,
                false,
                &runtime.page_search,
                KeymapDialog::None,
            ),
            crate::app::main_loop_helpers::RegistryActionDispatchEvaluation::Permitted(_)
        ));
        let rejected = executor.execute(command.clone());
        assert!(!rejected.success);
        assert_eq!(
            rejected.failure_reason,
            Some(crate::core::commands::types::CommandFailureReason::InvalidTaskTrackingData)
        );
        dispatch_crossterm_key_through_root_for_test(
            crossterm::event::KeyEvent::new(
                crossterm::event::KeyCode::Char(final_key),
                crossterm::event::KeyModifiers::NONE,
            ),
            &mut keymap,
            &mut executor,
            &mut runtime,
            &mut autocomplete_ui,
            &config,
        );
        assert_eq!(runtime.flash_message.as_deref(), Some(expected.as_str()));
        assert!(runtime.flash_pending_clear);
        assert_eq!(
            executor.document.get_block(&task).unwrap().text_content(),
            original
        );
        assert_eq!(executor.undo_stack_len(), undo_before);

        runtime.flash_message = None;
        runtime.flash_pending_clear = false;
        let mut quick_open = QuickOpenState::new(20);
        let mut rename_page_dialog = RenamePageDialogState::new();
        let mut delete_page_dialog = DeletePageDialogState::new();
        let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
        let mut should_render = false;
        dispatch_command_action(
            command,
            &mut executor,
            &mut runtime,
            &mut quick_open,
            &mut rename_page_dialog,
            &mut delete_page_dialog,
            &mut move_page_dialog,
            Path::new("/tmp"),
            &config,
            None,
            80,
            &mut should_render,
        );
        assert!(should_render);
        assert_eq!(runtime.flash_message.as_deref(), Some(expected.as_str()));
        assert_eq!(
            executor.document.get_block(&task).unwrap().text_content(),
            original
        );
        assert_eq!(executor.undo_stack_len(), undo_before);
    }
}

#[test]
fn tracking_prefix_revalidates_after_file_backed_page_reload() {
    let workspace = tempfile::tempdir().unwrap();
    let config = AppConfig::default();
    let (mut executor, mut runtime, _) = test_runtime_state_and_executor();
    let page = PageKey::from_name("Tracking Reload");
    executor
        .document
        .get_or_create_page(page.as_str().to_owned());
    let task = executor
        .document
        .create_block_with_text("TODO Reload target");
    executor.document.add_root_block_to_page(&page, task);
    executor.document.mark_page_dirty(&page);
    std::fs::create_dir_all(workspace.path().join("pages")).unwrap();
    crate::core::persistence::save_page(&mut executor.document, &page, workspace.path(), &config)
        .unwrap();
    let display_name = executor
        .document
        .get_page(&page)
        .unwrap()
        .display_name
        .clone();
    let path = crate::core::persistence::page_file_path(
        &page,
        &display_name,
        workspace.path(),
        &config.persistence,
        false,
    )
    .unwrap();
    executor.view_mode = crate::core::view_mode::ViewMode::single_page(page.clone());
    crate::core::commands::test_helpers::set_cursor(&mut executor, task, 4);

    let mut keymap = Keymap::arrow_first();
    let mut autocomplete_ui = crate::ui::autocomplete::PageLinkAutocompleteUiState::new();
    for (code, modifiers) in [
        (
            crossterm::event::KeyCode::Char('k'),
            crossterm::event::KeyModifiers::CONTROL,
        ),
        (
            crossterm::event::KeyCode::Char('z'),
            crossterm::event::KeyModifiers::NONE,
        ),
    ] {
        dispatch_crossterm_key_through_root_for_test(
            crossterm::event::KeyEvent::new(code, modifiers),
            &mut keymap,
            &mut executor,
            &mut runtime,
            &mut autocomplete_ui,
            &config,
        );
    }
    assert!(keymap.has_pending());

    std::fs::write(&path, "- DONE Reload target\n").unwrap();
    crate::core::reload::reload_page(
        &mut executor.document,
        &page,
        workspace.path(),
        None,
        &config,
    )
    .unwrap();
    let loaded_task = executor
        .document
        .blocks()
        .find(|block| block.text_content().contains("Reload target"))
        .expect("external source reloaded");
    let loaded_id = loaded_task.id;
    let loaded_text = loaded_task.text_content();
    let disk_text = std::fs::read_to_string(&path).unwrap();
    let undo_before = executor.undo_stack_len();

    dispatch_crossterm_key_through_root_for_test(
        crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::Char('s'),
            crossterm::event::KeyModifiers::NONE,
        ),
        &mut keymap,
        &mut executor,
        &mut runtime,
        &mut autocomplete_ui,
        &config,
    );

    assert_eq!(
        executor
            .document
            .get_block(&loaded_id)
            .unwrap()
            .text_content(),
        loaded_text
    );
    assert_eq!(executor.undo_stack_len(), undo_before);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), disk_text);
}

#[test]
fn tracking_prefix_is_cancelled_by_root_dispatched_pane_focus_change() {
    let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
    let page = PageKey::from_name("default");
    let task = executor.document.create_block_with_text("TODO Pane task");
    executor.document.add_root_block_to_page(&page, task);
    crate::core::commands::test_helpers::set_cursor(&mut executor, task, 4);
    let original = executor.document.get_block(&task).unwrap().text_content();
    let undo_before = executor.undo_stack_len();
    let mut keymap = Keymap::arrow_first();
    let mut autocomplete_ui = crate::ui::autocomplete::PageLinkAutocompleteUiState::new();
    let mut send =
        |code, modifiers, executor: &mut CommandExecutor, runtime: &mut AppRuntimeState| {
            dispatch_crossterm_key_through_root_for_test(
                crossterm::event::KeyEvent::new(code, modifiers),
                &mut keymap,
                executor,
                runtime,
                &mut autocomplete_ui,
                &config,
            );
        };

    send(
        crossterm::event::KeyCode::Char('k'),
        crossterm::event::KeyModifiers::CONTROL,
        &mut executor,
        &mut runtime,
    );
    send(
        crossterm::event::KeyCode::Char('o'),
        crossterm::event::KeyModifiers::NONE,
        &mut executor,
        &mut runtime,
    );
    assert!(executor.pane_state.reference().is_some());

    send(
        crossterm::event::KeyCode::Char('k'),
        crossterm::event::KeyModifiers::CONTROL,
        &mut executor,
        &mut runtime,
    );
    send(
        crossterm::event::KeyCode::Char('z'),
        crossterm::event::KeyModifiers::NONE,
        &mut executor,
        &mut runtime,
    );
    dispatch_key_action_for_test(
        KeyAction::Command(Command::FocusOtherPane),
        &mut executor,
        &mut runtime,
        &config,
    );
    assert_eq!(
        executor.pane_state.active_pane(),
        crate::core::view_state::PaneId::Reference
    );
    send(
        crossterm::event::KeyCode::Char('s'),
        crossterm::event::KeyModifiers::NONE,
        &mut executor,
        &mut runtime,
    );

    assert_eq!(
        executor.document.get_block(&task).unwrap().text_content(),
        original
    );
    assert_eq!(executor.undo_stack_len(), undo_before);
}

#[test]
fn tracking_keys_preserve_edit_text_and_pending_prefix_through_root_dispatch() {
    let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
    let page = PageKey::from_name("default");
    let task = executor
        .document
        .create_block_with_text("TODO Input ownership");
    executor.document.add_root_block_to_page(&page, task);
    crate::core::commands::test_helpers::set_cursor(&mut executor, task, 4);
    let original = executor.document.get_block(&task).unwrap().text_content();
    let mut keymap = Keymap::arrow_first();
    let mut autocomplete_ui = crate::ui::autocomplete::PageLinkAutocompleteUiState::new();

    dispatch_crossterm_key_through_root_for_test(
        crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::Char('x'),
            crossterm::event::KeyModifiers::NONE,
        ),
        &mut keymap,
        &mut executor,
        &mut runtime,
        &mut autocomplete_ui,
        &config,
    );
    let typed = executor.document.get_block(&task).unwrap().text_content();
    assert_eq!(typed, "TODOx Input ownership");
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(
        executor.document.get_block(&task).unwrap().text_content(),
        original
    );

    let undo_before = executor.undo_stack_len();
    for (code, modifiers) in [
        (
            crossterm::event::KeyCode::Char('k'),
            crossterm::event::KeyModifiers::CONTROL,
        ),
        (
            crossterm::event::KeyCode::Char('z'),
            crossterm::event::KeyModifiers::NONE,
        ),
    ] {
        dispatch_crossterm_key_through_root_for_test(
            crossterm::event::KeyEvent::new(code, modifiers),
            &mut keymap,
            &mut executor,
            &mut runtime,
            &mut autocomplete_ui,
            &config,
        );
    }
    assert!(keymap.has_pending());
    assert_eq!(
        executor.document.get_block(&task).unwrap().text_content(),
        original
    );
    assert_eq!(executor.undo_stack_len(), undo_before);
}

#[test]
fn focused_task_dialog_owns_tracking_prefix_input() {
    let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
    let page = PageKey::from_name("default");
    let task = executor.document.create_block_with_text("TODO Dialog task");
    executor.document.add_root_block_to_page(&page, task);
    assert!(executor.execute(Command::OpenTasksOverview).success);
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(task),
        multi_block_selection: None,
        table_row_selection: None,
    });
    runtime.task_due_dialog = Some(crate::ui::task_due_dialog::TaskDueDialogState {
        source_page: page,
        source_block: task,
        original_text: "TODO Dialog task".to_string(),
        task_label: "TODO Dialog task".to_string(),
        input: String::new(),
        cursor: 0,
        linked: false,
        has_due: false,
        remove_focused: false,
    });
    assert!(runtime.task_due_dialog.is_some());
    let original = executor.document.get_block(&task).unwrap().text_content();
    let undo_before = executor.undo_stack_len();

    for key in [
        NormalizedKey::new(NormalizedKeyCode::Char('k'), NormalizedModifiers::ctrl()),
        NormalizedKey::bare(NormalizedKeyCode::Char('z')),
        NormalizedKey::bare(NormalizedKeyCode::Char('s')),
    ] {
        dispatch_task_dialog_key_through_root_priority(&key, &mut executor, &mut runtime, &config);
    }

    assert!(runtime.task_due_dialog.is_some());
    assert_eq!(
        executor.document.get_block(&task).unwrap().text_content(),
        original
    );
    assert_eq!(executor.undo_stack_len(), undo_before);
}

#[test]
fn tracking_command_list_confirms_start_through_root_and_list_dispatch() {
    let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
    let page = PageKey::from_name("default");
    let task = executor
        .document
        .create_block_with_text("TODO Command list task");
    executor.document.add_root_block_to_page(&page, task);
    crate::core::commands::test_helpers::set_cursor(&mut executor, task, 4);
    let original = executor.document.get_block(&task).unwrap().text_content();
    let mut keymap = Keymap::arrow_first();
    let mut quick_open = QuickOpenState::new(20);
    let mut command_list = CommandListState::new();
    let mut workspace_switcher = WorkspaceSwitcherState::new();
    let mut rename_page_dialog = RenamePageDialogState::new();
    let mut delete_page_dialog = DeletePageDialogState::new();
    let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
    let mut should_render = false;
    let mut wrap_width = 80;

    let open_root = crate::app::runtime::input_dispatch::dispatch_root_input_event(
        crossterm::event::Event::Key(crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::F(1),
            crossterm::event::KeyModifiers::NONE,
        )),
        &config,
        &mut executor,
        &mut runtime,
        &mut wrap_width,
        &mut should_render,
    );
    let crate::app::runtime::input_dispatch::RootInputEvent::KeyPress(open_key) = open_root else {
        panic!("root did not preserve Command List shortcut input");
    };
    let open_outcome = dispatch_command_key_event(
        &NormalizedKey::from_crossterm(open_key),
        &mut keymap,
        &mut executor,
        &mut runtime,
        &mut quick_open,
        &mut command_list,
        &mut workspace_switcher,
        &mut rename_page_dialog,
        &mut delete_page_dialog,
        &mut move_page_dialog,
        &[],
        Path::new("/tmp"),
        &config,
        None,
        wrap_width,
        &mut should_render,
    );
    assert!(matches!(open_outcome, CommandDispatchOutcome::Handled));
    assert!(command_list.is_open());

    for ch in "tracking".chars() {
        let root = crate::app::runtime::input_dispatch::dispatch_root_input_event(
            crossterm::event::Event::Key(crossterm::event::KeyEvent::new(
                crossterm::event::KeyCode::Char(ch),
                crossterm::event::KeyModifiers::NONE,
            )),
            &config,
            &mut executor,
            &mut runtime,
            &mut wrap_width,
            &mut should_render,
        );
        let crate::app::runtime::input_dispatch::RootInputEvent::KeyPress(key) = root else {
            panic!("root did not preserve Command List filter input");
        };
        dispatch_command_list_key_event(
            &NormalizedKey::from_crossterm(key),
            &mut keymap,
            &mut executor,
            &mut runtime,
            &mut quick_open,
            &mut command_list,
            &mut workspace_switcher,
            &mut rename_page_dialog,
            &mut delete_page_dialog,
            &mut move_page_dialog,
            &[],
            Path::new("/tmp"),
            &config,
            None,
            wrap_width,
            &mut should_render,
        );
    }
    assert_eq!(
        command_list.selected_action(),
        Some(KeyAction::Command(Command::StartTaskTracking)),
        "filter={:?}, visible={:?}",
        command_list.filter_query(),
        command_list
            .visible_entries()
            .iter()
            .map(|entry| (&entry.label, &entry.action))
            .collect::<Vec<_>>()
    );
    let root = crate::app::runtime::input_dispatch::dispatch_root_input_event(
        crossterm::event::Event::Key(crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::Enter,
            crossterm::event::KeyModifiers::NONE,
        )),
        &config,
        &mut executor,
        &mut runtime,
        &mut wrap_width,
        &mut should_render,
    );
    let crate::app::runtime::input_dispatch::RootInputEvent::KeyPress(key) = root else {
        panic!("root did not preserve Command List confirmation input");
    };
    let outcome = dispatch_command_list_key_event(
        &NormalizedKey::from_crossterm(key),
        &mut keymap,
        &mut executor,
        &mut runtime,
        &mut quick_open,
        &mut command_list,
        &mut workspace_switcher,
        &mut rename_page_dialog,
        &mut delete_page_dialog,
        &mut move_page_dialog,
        &[],
        Path::new("/tmp"),
        &config,
        None,
        wrap_width,
        &mut should_render,
    );
    assert!(matches!(outcome, CommandDispatchOutcome::Handled));
    assert!(!command_list.is_open());
    let updated = executor.document.get_block(&task).unwrap().text_content();
    assert!(
        updated.starts_with("DOING Command list task\ntime:: "),
        "{updated:?}"
    );
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(
        executor.document.get_block(&task).unwrap().text_content(),
        original
    );
}

#[test]
fn tracking_command_list_confirmation_revalidates_invalid_tracking_data() {
    let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
    let page = PageKey::from_name("default");
    let task = executor
        .document
        .create_block_with_text("TODO Command list task");
    executor.document.add_root_block_to_page(&page, task);
    crate::core::commands::test_helpers::set_cursor(&mut executor, task, 4);
    let mut keymap = Keymap::arrow_first();
    let mut quick_open = QuickOpenState::new(20);
    let mut command_list = CommandListState::new();
    let mut workspace_switcher = WorkspaceSwitcherState::new();
    let mut rename_page_dialog = RenamePageDialogState::new();
    let mut delete_page_dialog = DeletePageDialogState::new();
    let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
    let mut should_render = false;
    let mut wrap_width = 80;

    let open_root = crate::app::runtime::input_dispatch::dispatch_root_input_event(
        crossterm::event::Event::Key(crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::F(1),
            crossterm::event::KeyModifiers::NONE,
        )),
        &config,
        &mut executor,
        &mut runtime,
        &mut wrap_width,
        &mut should_render,
    );
    let crate::app::runtime::input_dispatch::RootInputEvent::KeyPress(open_key) = open_root else {
        panic!("root did not preserve Command List shortcut input");
    };
    dispatch_command_key_event(
        &NormalizedKey::from_crossterm(open_key),
        &mut keymap,
        &mut executor,
        &mut runtime,
        &mut quick_open,
        &mut command_list,
        &mut workspace_switcher,
        &mut rename_page_dialog,
        &mut delete_page_dialog,
        &mut move_page_dialog,
        &[],
        Path::new("/tmp"),
        &config,
        None,
        wrap_width,
        &mut should_render,
    );
    assert!(command_list.is_open());

    for ch in "tracking".chars() {
        command_list.insert_filter_char(ch);
    }
    assert_eq!(
        command_list.selected_action(),
        Some(KeyAction::Command(Command::StartTaskTracking))
    );
    executor.document.get_block_mut(&task).unwrap().text =
        crate::core::text::TextBuffer::from_str("TODO Command list task\ntime:: malformed");
    let invalid_text = executor.document.get_block(&task).unwrap().text_content();
    let undo_before = executor.undo_stack_len();

    let confirm_root = crate::app::runtime::input_dispatch::dispatch_root_input_event(
        crossterm::event::Event::Key(crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::Enter,
            crossterm::event::KeyModifiers::NONE,
        )),
        &config,
        &mut executor,
        &mut runtime,
        &mut wrap_width,
        &mut should_render,
    );
    let crate::app::runtime::input_dispatch::RootInputEvent::KeyPress(confirm_key) = confirm_root
    else {
        panic!("root did not preserve Command List confirmation input");
    };
    dispatch_command_list_key_event(
        &NormalizedKey::from_crossterm(confirm_key),
        &mut keymap,
        &mut executor,
        &mut runtime,
        &mut quick_open,
        &mut command_list,
        &mut workspace_switcher,
        &mut rename_page_dialog,
        &mut delete_page_dialog,
        &mut move_page_dialog,
        &[],
        Path::new("/tmp"),
        &config,
        None,
        wrap_width,
        &mut should_render,
    );

    assert!(!command_list.is_open());
    assert_eq!(
        runtime.flash_message.as_deref(),
        Some(
            rust_i18n::t!("time_tracking.invalid_entries")
                .to_string()
                .as_str()
        )
    );
    assert_eq!(
        executor.document.get_block(&task).unwrap().text_content(),
        invalid_text
    );
    assert_eq!(executor.undo_stack_len(), undo_before);
}

fn dispatch_crossterm_key_through_root_for_test(
    key: crossterm::event::KeyEvent,
    keymap: &mut Keymap,
    executor: &mut CommandExecutor,
    runtime: &mut AppRuntimeState,
    autocomplete_ui: &mut crate::ui::autocomplete::PageLinkAutocompleteUiState,
    config: &AppConfig,
) {
    let mut wrap_width = 80;
    let mut should_render = false;
    let root_event = crate::app::runtime::input_dispatch::dispatch_root_input_event(
        crossterm::event::Event::Key(key),
        config,
        executor,
        runtime,
        &mut wrap_width,
        &mut should_render,
    );
    let crate::app::runtime::input_dispatch::RootInputEvent::KeyPress(key) = root_event else {
        panic!("root dispatcher did not classify keypress");
    };
    let mut quick_open = QuickOpenState::new(20);
    let mut command_list = CommandListState::new();
    let mut workspace_switcher = WorkspaceSwitcherState::new();
    let mut rename_page_dialog = RenamePageDialogState::new();
    let mut delete_page_dialog = DeletePageDialogState::new();
    let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
    let normalized = NormalizedKey::from_crossterm(key);
    let link_index = executor.link_index().clone();
    if crate::app::runtime::input_dispatch::autocomplete::dispatch_page_link_autocomplete_key_event(
        &normalized,
        executor,
        runtime,
        &link_index,
        autocomplete_ui,
        &mut should_render,
    ) {
        return;
    }
    let outcome = dispatch_command_key_event(
        &normalized,
        keymap,
        executor,
        runtime,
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
        wrap_width,
        &mut should_render,
    );
    assert!(matches!(outcome, CommandDispatchOutcome::Handled));
}

fn dispatch_synthetic_escape_through_root_for_test(
    keymap: &mut Keymap,
    executor: &mut CommandExecutor,
    runtime: &mut AppRuntimeState,
    autocomplete_ui: &mut crate::ui::autocomplete::PageLinkAutocompleteUiState,
    config: &AppConfig,
) {
    let mut quick_open = QuickOpenState::new(20);
    let mut command_list = CommandListState::new();
    let mut workspace_switcher = WorkspaceSwitcherState::new();
    let mut rename_page_dialog = RenamePageDialogState::new();
    let mut delete_page_dialog = DeletePageDialogState::new();
    let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
    let mut pending_alt_escape = None;
    let mut width = 80;
    let mut should_render = true;
    let raw_escape = crate::app::runtime::input_dispatch::dispatch_root_input_event(
        crossterm::event::Event::Key(crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::Esc,
            crossterm::event::KeyModifiers::NONE,
        )),
        config,
        executor,
        runtime,
        &mut width,
        &mut should_render,
    );
    assert_eq!(
        crate::app::runtime::runner::preprocess_plain_escape(
            &raw_escape,
            false,
            crate::app::runtime::runner::PlainEscapePrecheckContext {
                keymap,
                pending_alt_escape: &mut pending_alt_escape,
                runtime_state: runtime,
                rename_page_dialog: &mut rename_page_dialog,
                delete_page_dialog: &mut delete_page_dialog,
                move_page_dialog: &mut move_page_dialog,
                workspace_switcher: &mut workspace_switcher,
                command_list: &mut command_list,
                quick_open: &mut quick_open,
                should_render: &mut should_render,
            },
        ),
        crate::app::runtime::runner::PlainEscapePrecheckResult::Consume
    );
    assert!(pending_alt_escape.is_some());

    pending_alt_escape = Some(std::time::Instant::now() - std::time::Duration::from_secs(1));
    let mut mutable_config = config.clone();
    let link_index = executor.link_index().clone();
    let gate = crate::app::runtime::event_loop::poll_event_gate(
        &mut mutable_config,
        Path::new("/tmp"),
        executor,
        runtime,
        &link_index,
        None,
        &mut pending_alt_escape,
        std::time::Duration::from_millis(1),
        true,
        &crate::ui::inline_images::InlineImageRenderMachine::Disabled,
    )
    .unwrap();
    assert!(gate.synthetic_escape);
    let synthetic_event = crate::app::runtime::input_dispatch::dispatch_root_input_event(
        gate.polled_event.expect("event loop emits delayed Escape"),
        config,
        executor,
        runtime,
        &mut width,
        &mut should_render,
    );
    assert_eq!(
        crate::app::runtime::runner::preprocess_plain_escape(
            &synthetic_event,
            gate.synthetic_escape,
            crate::app::runtime::runner::PlainEscapePrecheckContext {
                keymap,
                pending_alt_escape: &mut pending_alt_escape,
                runtime_state: runtime,
                rename_page_dialog: &mut rename_page_dialog,
                delete_page_dialog: &mut delete_page_dialog,
                move_page_dialog: &mut move_page_dialog,
                workspace_switcher: &mut workspace_switcher,
                command_list: &mut command_list,
                quick_open: &mut quick_open,
                should_render: &mut should_render,
            },
        ),
        crate::app::runtime::runner::PlainEscapePrecheckResult::NotApplicable
    );
    let crate::app::runtime::input_dispatch::RootInputEvent::KeyPress(key) = synthetic_event else {
        panic!("synthetic Escape must be a keypress");
    };
    let normalized = NormalizedKey::from_crossterm(key);
    assert!(crate::app::runtime::input_dispatch::autocomplete::dispatch_page_link_autocomplete_key_event(
        &normalized,
        executor,
        runtime,
        &link_index,
        autocomplete_ui,
        &mut should_render,
    ));
}

#[test]
fn frontmatter_key_completion_persistent_down_enter_selects_nondefault() {
    let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
    let page = PageKey::from_name("default");
    let source = executor
        .document
        .create_block_with_text("Source\nalias:: x\ntags:: y");
    executor.document.add_root_block_to_page(&page, source);
    let target = executor.document.add_property_block(&page, "").unwrap();
    let roots_before = executor.document.get_page(&page).unwrap().root_blocks.len();
    crate::core::commands::test_helpers::set_cursor(&mut executor, target, 0);
    let mut keymap = Keymap::arrow_first();
    let mut autocomplete_ui = crate::ui::autocomplete::PageLinkAutocompleteUiState::new();
    for ch in [':', ':'] {
        dispatch_crossterm_key_through_root_for_test(
            crossterm::event::KeyEvent::new(
                crossterm::event::KeyCode::Char(ch),
                crossterm::event::KeyModifiers::NONE,
            ),
            &mut keymap,
            &mut executor,
            &mut runtime,
            &mut autocomplete_ui,
            &config,
        );
    }
    for code in [
        crossterm::event::KeyCode::Down,
        crossterm::event::KeyCode::Up,
        crossterm::event::KeyCode::Down,
        crossterm::event::KeyCode::Enter,
    ] {
        dispatch_crossterm_key_through_root_for_test(
            crossterm::event::KeyEvent::new(code, crossterm::event::KeyModifiers::NONE),
            &mut keymap,
            &mut executor,
            &mut runtime,
            &mut autocomplete_ui,
            &config,
        );
    }
    assert_eq!(
        executor.document.get_block(&target).unwrap().text_content(),
        "tags:: "
    );
    assert_eq!(
        executor.document.get_page(&page).unwrap().root_blocks.len(),
        roots_before
    );
}

#[test]
fn frontmatter_key_empty_match_enter_and_escape_are_root_routed_without_split() {
    for (query, key) in [("::zzzz", crossterm::event::KeyCode::Enter)] {
        let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
        let page = PageKey::from_name("default");
        let target = executor.document.add_property_block(&page, "").unwrap();
        crate::core::commands::test_helpers::set_cursor(&mut executor, target, 0);
        let roots_before = executor.document.get_page(&page).unwrap().root_blocks.len();
        let mut keymap = Keymap::arrow_first();
        let mut ui = crate::ui::autocomplete::PageLinkAutocompleteUiState::new();
        for ch in query.chars() {
            dispatch_crossterm_key_through_root_for_test(
                crossterm::event::KeyEvent::new(
                    crossterm::event::KeyCode::Char(ch),
                    crossterm::event::KeyModifiers::NONE,
                ),
                &mut keymap,
                &mut executor,
                &mut runtime,
                &mut ui,
                &config,
            );
        }
        let text_before_action = executor.document.get_block(&target).unwrap().text_content();
        dispatch_crossterm_key_through_root_for_test(
            crossterm::event::KeyEvent::new(key, crossterm::event::KeyModifiers::NONE),
            &mut keymap,
            &mut executor,
            &mut runtime,
            &mut ui,
            &config,
        );
        assert_eq!(
            executor.document.get_block(&target).unwrap().text_content(),
            text_before_action
        );
        assert_eq!(
            executor.document.get_page(&page).unwrap().root_blocks.len(),
            roots_before
        );
    }
}

#[test]
fn delayed_escape_closes_frontmatter_and_content_completion_after_runner_precheck() {
    for frontmatter in [true, false] {
        let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
        let page = PageKey::from_name("default");
        let target = if frontmatter {
            executor.document.add_property_block(&page, "").unwrap()
        } else {
            let block = executor.document.create_block_with_text("Heading\n");
            executor.document.add_root_block_to_page(&page, block);
            block
        };
        crate::core::commands::test_helpers::set_cursor(
            &mut executor,
            target,
            if frontmatter { 0 } else { "Heading\n".len() },
        );
        let mut keymap = Keymap::arrow_first();
        let mut ui = crate::ui::autocomplete::PageLinkAutocompleteUiState::new();
        let roots_before = executor.document.get_page(&page).unwrap().root_blocks.len();
        for ch in "::".chars() {
            dispatch_crossterm_key_through_root_for_test(
                crossterm::event::KeyEvent::new(
                    crossterm::event::KeyCode::Char(ch),
                    crossterm::event::KeyModifiers::NONE,
                ),
                &mut keymap,
                &mut executor,
                &mut runtime,
                &mut ui,
                &config,
            );
        }
        let expected = if frontmatter { "::" } else { "Heading\n::" };
        assert_eq!(
            executor.document.get_block(&target).unwrap().text_content(),
            expected
        );
        assert!(if frontmatter {
            executor.property_autocomplete.is_some()
        } else {
            executor.content_block_key_autocomplete.is_some()
        });
        let history_before_escape = executor.undo_stack_len();
        dispatch_synthetic_escape_through_root_for_test(
            &mut keymap,
            &mut executor,
            &mut runtime,
            &mut ui,
            &config,
        );
        assert!(executor.property_autocomplete.is_none());
        assert!(executor.content_block_key_autocomplete.is_none());
        assert_eq!(
            executor.document.get_block(&target).unwrap().text_content(),
            expected
        );
        assert_eq!(
            executor.document.get_page(&page).unwrap().root_blocks.len(),
            roots_before
        );
        assert_eq!(executor.undo_stack_len(), history_before_escape);
    }
}

#[test]
fn cursor_movement_passively_dismisses_frontmatter_and_content_completion() {
    for frontmatter in [true, false] {
        let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
        let page = PageKey::from_name("default");
        let source = executor
            .document
            .create_block_with_text("Seed\nstatus:: active");
        executor.document.add_root_block_to_page(&page, source);
        let target = if frontmatter {
            executor.document.add_property_block(&page, "").unwrap()
        } else {
            let block = executor.document.create_block_with_text("Heading\n");
            executor.document.add_root_block_to_page(&page, block);
            block
        };
        crate::core::commands::test_helpers::set_cursor(
            &mut executor,
            target,
            if frontmatter { 0 } else { "Heading\n".len() },
        );
        let mut keymap = Keymap::arrow_first();
        let mut ui = crate::ui::autocomplete::PageLinkAutocompleteUiState::new();
        for ch in "::sta".chars() {
            dispatch_crossterm_key_through_root_for_test(
                crossterm::event::KeyEvent::new(
                    crossterm::event::KeyCode::Char(ch),
                    crossterm::event::KeyModifiers::NONE,
                ),
                &mut keymap,
                &mut executor,
                &mut runtime,
                &mut ui,
                &config,
            );
        }
        assert!(if frontmatter {
            executor.property_autocomplete.is_some()
        } else {
            executor.content_block_key_autocomplete.is_some()
        });
        dispatch_synthetic_escape_through_root_for_test(
            &mut keymap,
            &mut executor,
            &mut runtime,
            &mut ui,
            &config,
        );
        assert!(executor.property_autocomplete.is_none());
        assert!(executor.content_block_key_autocomplete.is_none());
        let text_before_navigation = executor.document.get_block(&target).unwrap().text_content();
        let history_before_navigation = executor.undo_stack_len();
        for code in [
            crossterm::event::KeyCode::Left,
            crossterm::event::KeyCode::Right,
        ] {
            dispatch_crossterm_key_through_root_for_test(
                crossterm::event::KeyEvent::new(code, crossterm::event::KeyModifiers::NONE),
                &mut keymap,
                &mut executor,
                &mut runtime,
                &mut ui,
                &config,
            );
            assert!(executor.property_autocomplete.is_none());
            assert!(executor.content_block_key_autocomplete.is_none());
        }
        assert_eq!(
            executor.document.get_block(&target).unwrap().text_content(),
            text_before_navigation
        );
        assert_eq!(executor.undo_stack_len(), history_before_navigation);
    }
}

#[test]
fn link_and_tag_popups_take_precedence_over_content_key_completion() {
    for (prefix, expected_link, expected_tag) in [("[[", true, false), ("#", false, true)] {
        let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
        let page = PageKey::from_name("default");
        let target = executor.document.create_block_with_text("");
        executor.document.add_root_block_to_page(&page, target);
        let seed = executor.document.create_block_with_text("Seed #Existing");
        executor.document.add_root_block_to_page(&page, seed);
        executor
            .link_index()
            .borrow_mut()
            .rebuild_from_document(&executor.document);
        crate::core::commands::test_helpers::set_cursor(&mut executor, target, 0);
        let mut keymap = Keymap::arrow_first();
        let mut ui = crate::ui::autocomplete::PageLinkAutocompleteUiState::new();
        for ch in prefix.chars() {
            dispatch_crossterm_key_through_root_for_test(
                crossterm::event::KeyEvent::new(
                    crossterm::event::KeyCode::Char(ch),
                    crossterm::event::KeyModifiers::NONE,
                ),
                &mut keymap,
                &mut executor,
                &mut runtime,
                &mut ui,
                &config,
            );
        }
        assert_eq!(executor.page_link_autocomplete.is_some(), expected_link);
        assert_eq!(executor.tag_autocomplete.is_some(), expected_tag);
        assert!(executor.content_block_key_autocomplete.is_none());
    }
}

#[test]
fn page_link_popup_supersedes_content_key_session_and_accepts_through_root_route() {
    let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
    let page = PageKey::from_name("default");
    executor.document.get_or_create_page("Alice".into());
    let target = executor.document.create_block_with_text("Heading\n");
    executor.document.add_root_block_to_page(&page, target);
    crate::core::commands::test_helpers::set_cursor(&mut executor, target, "Heading\n".len());
    let root_count = executor.document.get_page(&page).unwrap().root_blocks.len();
    let mut keymap = Keymap::arrow_first();
    let mut ui = crate::ui::autocomplete::PageLinkAutocompleteUiState::new();

    for ch in "::".chars() {
        dispatch_crossterm_key_through_root_for_test(
            crossterm::event::KeyEvent::new(
                crossterm::event::KeyCode::Char(ch),
                crossterm::event::KeyModifiers::NONE,
            ),
            &mut keymap,
            &mut executor,
            &mut runtime,
            &mut ui,
            &config,
        );
    }
    assert!(executor.content_block_key_autocomplete.is_some());

    for ch in "[[Alice".chars() {
        dispatch_crossterm_key_through_root_for_test(
            crossterm::event::KeyEvent::new(
                crossterm::event::KeyCode::Char(ch),
                crossterm::event::KeyModifiers::NONE,
            ),
            &mut keymap,
            &mut executor,
            &mut runtime,
            &mut ui,
            &config,
        );
    }
    assert!(executor.content_block_key_autocomplete.is_none());
    assert_eq!(
        executor
            .page_link_autocomplete
            .as_ref()
            .map(|state| state.query.as_str()),
        Some("Alice")
    );
    let text_before_accept = executor.document.get_block(&target).unwrap().text_content();
    let undo_before_accept = executor.undo_stack_len();
    dispatch_crossterm_key_through_root_for_test(
        crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::Enter,
            crossterm::event::KeyModifiers::NONE,
        ),
        &mut keymap,
        &mut executor,
        &mut runtime,
        &mut ui,
        &config,
    );

    assert_eq!(
        executor.document.get_block(&target).unwrap().text_content(),
        "Heading\n::[[Alice]]"
    );
    assert!(executor.undo_stack_len() > undo_before_accept);
    assert_eq!(
        executor.document.get_page(&page).unwrap().root_blocks.len(),
        root_count
    );
    assert!(matches!(
        executor.editor_mode(),
        crate::core::commands::EditorMode::Edit { cursor, .. }
            if cursor.block_id == target && cursor.byte_offset == "Heading\n::[[Alice]]".len()
    ));
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(
        executor.document.get_block(&target).unwrap().text_content(),
        text_before_accept
    );
    assert_eq!(
        executor.document.get_page(&page).unwrap().root_blocks.len(),
        root_count
    );
}

#[test]
fn content_key_completion_stays_closed_in_fenced_and_read_only_sources() {
    for scenario in ["fenced", "read-only"] {
        let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
        let page = PageKey::from_name("default");
        let (text, cursor) = if scenario == "fenced" {
            ("```\n", "```\n".len())
        } else {
            ("Heading\n", "Heading\n".len())
        };
        let target = executor.document.create_block_with_text(text);
        executor.document.add_root_block_to_page(&page, target);
        executor.view_mode = crate::core::view_mode::ViewMode::single_page(page.clone());
        crate::core::commands::test_helpers::set_cursor(&mut executor, target, cursor);
        if scenario == "read-only" {
            executor.set_editor_mode(crate::core::commands::EditorMode::Select {
                selected_block: Some(target),
                multi_block_selection: None,
                table_row_selection: None,
            });
        }
        let mut keymap = Keymap::arrow_first();
        let mut ui = crate::ui::autocomplete::PageLinkAutocompleteUiState::new();
        for ch in [':', ':'] {
            dispatch_crossterm_key_through_root_for_test(
                crossterm::event::KeyEvent::new(
                    crossterm::event::KeyCode::Char(ch),
                    crossterm::event::KeyModifiers::NONE,
                ),
                &mut keymap,
                &mut executor,
                &mut runtime,
                &mut ui,
                &config,
            );
        }
        assert!(
            executor.content_block_key_autocomplete.is_none(),
            "{scenario}"
        );
        let expected = match scenario {
            "fenced" => "```\n::",
            "read-only" => "Heading\n",
            _ => unreachable!(),
        };
        assert_eq!(
            executor.document.get_block(&target).unwrap().text_content(),
            expected,
            "{scenario}"
        );
    }
}

#[test]
fn content_key_session_cannot_follow_real_navigation_to_another_page() {
    let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
    let source_page = PageKey::from_name("Completion source");
    let target_page = PageKey::from_name("Navigation target");
    executor
        .document
        .get_or_create_page(source_page.as_str().to_owned());
    executor
        .document
        .get_or_create_page(target_page.as_str().to_owned());
    let source = executor.document.create_block_with_text("Heading\n");
    let target = executor.document.create_block_with_text("Target body");
    executor
        .document
        .add_root_block_to_page(&source_page, source);
    executor
        .document
        .add_root_block_to_page(&target_page, target);
    executor.view_mode = crate::core::view_mode::ViewMode::single_page(source_page);
    crate::core::commands::test_helpers::set_cursor(&mut executor, source, "Heading\n".len());
    let mut keymap = Keymap::arrow_first();
    let mut ui = crate::ui::autocomplete::PageLinkAutocompleteUiState::new();
    for ch in "::".chars() {
        dispatch_crossterm_key_through_root_for_test(
            crossterm::event::KeyEvent::new(
                crossterm::event::KeyCode::Char(ch),
                crossterm::event::KeyModifiers::NONE,
            ),
            &mut keymap,
            &mut executor,
            &mut runtime,
            &mut ui,
            &config,
        );
    }
    let stale_session = executor
        .content_block_key_autocomplete
        .clone()
        .expect("source session opened before navigation");
    let source_before_navigation = executor.document.get_block(&source).unwrap().text_content();
    let history_before_navigation = executor.undo_stack_len();
    assert!(
        executor
            .execute(Command::OpenPageByName {
                query: "Navigation target".to_owned(),
            })
            .success
    );
    assert_eq!(
        executor.view_mode,
        crate::core::view_mode::ViewMode::single_page(target_page)
    );
    assert!(executor.content_block_key_autocomplete.is_none());
    assert_eq!(
        executor.document.get_block(&source).unwrap().text_content(),
        source_before_navigation
    );
    assert_eq!(
        executor.document.get_block(&target).unwrap().text_content(),
        "Target body"
    );
    assert_eq!(executor.undo_stack_len(), history_before_navigation);
    executor.content_block_key_autocomplete = Some(stale_session);
    let stale_result = executor.execute(Command::InsertContentBlockKeyAutocomplete {
        replacement: "status".to_owned(),
    });
    assert!(!stale_result.success);
    assert_eq!(
        executor.document.get_block(&source).unwrap().text_content(),
        source_before_navigation
    );
    assert_eq!(
        executor.document.get_block(&target).unwrap().text_content(),
        "Target body"
    );
    assert_eq!(executor.undo_stack_len(), history_before_navigation);
}

#[test]
fn rendered_query_result_rows_are_read_only_for_content_key_completion() {
    let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
    let page = PageKey::from_name("Query result source");
    executor
        .document
        .get_or_create_page(page.as_str().to_owned());
    let result_source = executor
        .document
        .create_block_with_text("Needle result\nstatus:: active");
    let query = executor.document.create_block_with_text(
        "{{query\nFROM blocks\nWHERE block.text CONTAINS \"Needle result\"\nSELECT block.text \"Text\"\nVIEW LIST\n}}",
    );
    executor
        .document
        .add_root_block_to_page(&page, result_source);
    executor.document.add_root_block_to_page(&page, query);
    let block = executor.document.get_block(&query).unwrap();
    let ast = crate::core::query_block::analyze_query_block(&block.text_content())
        .unwrap()
        .analysis
        .unwrap();
    let result = crate::core::query_block::execute_query_for_block(
        &executor.document,
        query,
        block.revision,
        &ast,
    );
    assert!(!result.rows.is_empty());
    let rendered = crate::core::query_block::format_query_result(&result, ast.view, "empty");
    assert!(rendered.contains("Needle result"));
    executor.view_mode = crate::core::view_mode::ViewMode::single_page(page.clone());
    executor.set_editor_mode(crate::core::commands::EditorMode::Select {
        selected_block: Some(query),
        multi_block_selection: None,
        table_row_selection: Some(
            crate::core::commands::types::TableRowSelection::query_result_row_for_source(
                0,
                page,
                Some(result_source),
            ),
        ),
    });
    let source_before = executor
        .document
        .get_block(&result_source)
        .unwrap()
        .text_content();
    let query_before = executor.document.get_block(&query).unwrap().text_content();
    let history_before = executor.undo_stack_len();
    let mut keymap = Keymap::arrow_first();
    let mut ui = crate::ui::autocomplete::PageLinkAutocompleteUiState::new();
    for ch in "::".chars() {
        dispatch_crossterm_key_through_root_for_test(
            crossterm::event::KeyEvent::new(
                crossterm::event::KeyCode::Char(ch),
                crossterm::event::KeyModifiers::NONE,
            ),
            &mut keymap,
            &mut executor,
            &mut runtime,
            &mut ui,
            &config,
        );
    }
    assert!(executor.content_block_key_autocomplete.is_none());
    assert_eq!(
        executor
            .document
            .get_block(&result_source)
            .unwrap()
            .text_content(),
        source_before
    );
    assert_eq!(
        executor.document.get_block(&query).unwrap().text_content(),
        query_before
    );
    assert_eq!(executor.undo_stack_len(), history_before);
}

#[test]
fn content_key_completion_is_not_authorised_in_property_key_target_view() {
    let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
    let page = PageKey::from_name("Derived source");
    executor
        .document
        .get_or_create_page(page.as_str().to_owned());
    let target = executor.document.create_block_with_text("Heading\n");
    executor.document.add_root_block_to_page(&page, target);
    executor.view_mode = crate::core::view_mode::ViewMode::single_page(page);
    crate::core::commands::test_helpers::set_cursor(&mut executor, target, "Heading\n".len());
    let mut keymap = Keymap::arrow_first();
    let mut ui = crate::ui::autocomplete::PageLinkAutocompleteUiState::new();
    for ch in "::".chars() {
        dispatch_crossterm_key_through_root_for_test(
            crossterm::event::KeyEvent::new(
                crossterm::event::KeyCode::Char(ch),
                crossterm::event::KeyModifiers::NONE,
            ),
            &mut keymap,
            &mut executor,
            &mut runtime,
            &mut ui,
            &config,
        );
    }
    let stale_state = executor
        .content_block_key_autocomplete
        .clone()
        .expect("normal editable source opens content-key session");

    executor.view_mode = crate::core::view_mode::ViewMode::PropertyKeyTarget {
        property_key: "status".into(),
    };
    crate::core::commands::test_helpers::set_cursor(&mut executor, target, "Heading\n".len());
    for ch in "::".chars() {
        dispatch_crossterm_key_through_root_for_test(
            crossterm::event::KeyEvent::new(
                crossterm::event::KeyCode::Char(ch),
                crossterm::event::KeyModifiers::NONE,
            ),
            &mut keymap,
            &mut executor,
            &mut runtime,
            &mut ui,
            &config,
        );
    }
    assert!(executor.content_block_key_autocomplete.is_none());

    let source_before_command = executor.document.get_block(&target).unwrap().text_content();
    let undo_before_command = executor.undo_stack_len();
    executor.content_block_key_autocomplete = Some(stale_state);
    let result = executor.execute(Command::InsertContentBlockKeyAutocomplete {
        replacement: "status".into(),
    });
    assert!(
        !result.success,
        "stale session must not authorize derived-view edits"
    );
    assert_eq!(
        executor.document.get_block(&target).unwrap().text_content(),
        source_before_command
    );
    assert_eq!(executor.undo_stack_len(), undo_before_command);
}

#[test]
fn journal_content_key_completion_saves_and_reloads_without_frontmatter_completion() {
    let workspace = tempfile::tempdir().unwrap();
    let config = AppConfig::default();
    let date = chrono::NaiveDate::from_ymd_opt(2027, 2, 3).unwrap();
    let journal_name = crate::core::journal::format_journal_filename(date);
    let journal_dir = workspace.path().join(&config.persistence.journal_directory);
    std::fs::create_dir_all(&journal_dir).unwrap();
    let journal_path = journal_dir.join(format!("{journal_name}.md"));
    std::fs::write(
        &journal_path,
        "- Seed\n  status:: active\n- Heading\n  \n  Tail\n",
    )
    .unwrap();

    let (mut executor, mut runtime, _) = test_runtime_state_and_executor();
    executor.document = crate::core::persistence::load_document(workspace.path(), &config).unwrap();
    let journal_page = PageKey::from_name(&journal_name);
    let target = executor
        .document
        .blocks()
        .find(|block| block.text_content().contains("Heading"))
        .expect("journal source loaded")
        .id;
    executor.view_mode = crate::core::view_mode::ViewMode::single_page(journal_page.clone());
    crate::core::commands::test_helpers::set_cursor(&mut executor, target, "Heading\n".len());
    let mut keymap = Keymap::arrow_first();
    let mut ui = crate::ui::autocomplete::PageLinkAutocompleteUiState::new();
    for ch in "::sta".chars() {
        dispatch_crossterm_key_through_root_for_test(
            crossterm::event::KeyEvent::new(
                crossterm::event::KeyCode::Char(ch),
                crossterm::event::KeyModifiers::NONE,
            ),
            &mut keymap,
            &mut executor,
            &mut runtime,
            &mut ui,
            &config,
        );
    }
    assert!(
        executor.content_block_key_autocomplete.is_some(),
        "text={:?}, mode={:?}, page={:?}",
        executor.document.get_block(&target).unwrap().text_content(),
        executor.editor_mode(),
        executor.current_view_target()
    );
    dispatch_crossterm_key_through_root_for_test(
        crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::Enter,
            crossterm::event::KeyModifiers::NONE,
        ),
        &mut keymap,
        &mut executor,
        &mut runtime,
        &mut ui,
        &config,
    );
    assert_eq!(
        executor.document.get_block(&target).unwrap().text_content(),
        "Heading\nstatus:: \nTail"
    );
    crate::core::persistence::save_page(
        &mut executor.document,
        &journal_page,
        workspace.path(),
        &config,
    )
    .unwrap();
    assert_eq!(
        std::fs::read_to_string(&journal_path).unwrap(),
        "- Seed\n  status:: active\n- Heading\n  status:: \n  Tail\n"
    );
    let reloaded = crate::core::persistence::load_document(workspace.path(), &config).unwrap();
    let reloaded_page = reloaded.get_page(&journal_page).expect("journal reloads");
    let ordered = reloaded_page
        .root_blocks
        .iter()
        .map(|id| reloaded.get_block(id).unwrap().text_content())
        .collect::<Vec<_>>();
    assert_eq!(
        ordered,
        ["Seed\nstatus:: active", "Heading\nstatus:: \nTail"]
    );
    let property = executor
        .document
        .add_property_block(&journal_page, "")
        .expect("journal frontmatter fixture");
    crate::core::commands::test_helpers::set_cursor(&mut executor, property, 0);
    dispatch_crossterm_key_through_root_for_test(
        crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::Char(':'),
            crossterm::event::KeyModifiers::NONE,
        ),
        &mut keymap,
        &mut executor,
        &mut runtime,
        &mut ui,
        &config,
    );
    dispatch_crossterm_key_through_root_for_test(
        crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::Char(':'),
            crossterm::event::KeyModifiers::NONE,
        ),
        &mut keymap,
        &mut executor,
        &mut runtime,
        &mut ui,
        &config,
    );
    assert!(executor.property_autocomplete.is_none());
}

#[test]
fn mounted_content_key_completion_saves_to_mount_and_reloads_with_mounted_origin() {
    let workspace = tempfile::tempdir().unwrap();
    let mount_root = tempfile::tempdir().unwrap();
    let config = AppConfig::default();
    std::fs::create_dir_all(workspace.path().join(".sinota")).unwrap();
    std::fs::write(
        workspace.path().join(".sinota/mounts.toml"),
        format!(
            "[mounts.kb]\npath = {}\n",
            crate::core::mounts::path_to_toml_string_for_tests(mount_root.path())
        ),
    )
    .unwrap();
    let mounted_path = mount_root.path().join("Mounted Completion.md");
    std::fs::write(
        &mounted_path,
        "- Seed\n  status:: active\n- Heading\n  \n  Tail\n",
    )
    .unwrap();

    let (mut executor, mut runtime, _) = test_runtime_state_and_executor();
    executor.document = crate::core::persistence::load_document(workspace.path(), &config).unwrap();
    let page = PageKey::from_name("Mounted Completion");
    let target = executor
        .document
        .blocks()
        .find(|block| block.text_content().starts_with("Heading"))
        .expect("mounted source loaded")
        .id;
    assert!(matches!(
        executor.document.get_page(&page).unwrap().origin,
        crate::core::document::PageOrigin::Mounted { ref mount_alias, .. }
            if mount_alias == "kb"
    ));
    executor.view_mode = crate::core::view_mode::ViewMode::single_page(page.clone());
    crate::core::commands::test_helpers::set_cursor(&mut executor, target, "Heading\n".len());
    let mut keymap = Keymap::arrow_first();
    let mut ui = crate::ui::autocomplete::PageLinkAutocompleteUiState::new();
    for ch in "::sta".chars() {
        dispatch_crossterm_key_through_root_for_test(
            crossterm::event::KeyEvent::new(
                crossterm::event::KeyCode::Char(ch),
                crossterm::event::KeyModifiers::NONE,
            ),
            &mut keymap,
            &mut executor,
            &mut runtime,
            &mut ui,
            &config,
        );
    }
    assert!(executor.content_block_key_autocomplete.is_some());
    dispatch_crossterm_key_through_root_for_test(
        crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::Enter,
            crossterm::event::KeyModifiers::NONE,
        ),
        &mut keymap,
        &mut executor,
        &mut runtime,
        &mut ui,
        &config,
    );
    assert_eq!(
        executor.document.get_block(&target).unwrap().text_content(),
        "Heading\nstatus:: \nTail"
    );
    crate::core::persistence::save_page(&mut executor.document, &page, workspace.path(), &config)
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(&mounted_path).unwrap(),
        "- Seed\n  status:: active\n- Heading\n  status:: \n  Tail\n"
    );
    let reloaded = crate::core::persistence::load_document(workspace.path(), &config).unwrap();
    let loaded_page = reloaded.get_page(&page).expect("mounted page reloads");
    assert!(matches!(
        loaded_page.origin,
        crate::core::document::PageOrigin::Mounted { ref mount_alias, .. }
            if mount_alias == "kb"
    ));
    let ordered = loaded_page
        .root_blocks
        .iter()
        .map(|id| reloaded.get_block(id).unwrap().text_content())
        .collect::<Vec<_>>();
    assert_eq!(
        ordered,
        ["Seed\nstatus:: active", "Heading\nstatus:: \nTail"]
    );
}

#[test]
fn content_key_completion_empty_match_and_escape_do_not_split_through_root_route() {
    for query in ["::no-such-key"] {
        let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
        let page = PageKey::from_name("default");
        let target = executor.document.create_block_with_text("Heading\n\nTail");
        executor.document.add_root_block_to_page(&page, target);
        crate::core::commands::test_helpers::set_cursor(&mut executor, target, "Heading\n".len());
        let roots_before = executor.document.get_page(&page).unwrap().root_blocks.len();
        let mut keymap = Keymap::arrow_first();
        let mut autocomplete_ui = crate::ui::autocomplete::PageLinkAutocompleteUiState::new();
        for ch in query.chars() {
            dispatch_crossterm_key_through_root_for_test(
                crossterm::event::KeyEvent::new(
                    crossterm::event::KeyCode::Char(ch),
                    crossterm::event::KeyModifiers::NONE,
                ),
                &mut keymap,
                &mut executor,
                &mut runtime,
                &mut autocomplete_ui,
                &config,
            );
        }
        let before = executor.document.get_block(&target).unwrap().text_content();
        dispatch_crossterm_key_through_root_for_test(
            crossterm::event::KeyEvent::new(
                crossterm::event::KeyCode::Enter,
                crossterm::event::KeyModifiers::NONE,
            ),
            &mut keymap,
            &mut executor,
            &mut runtime,
            &mut autocomplete_ui,
            &config,
        );
        assert_eq!(
            executor.document.get_block(&target).unwrap().text_content(),
            before
        );
        assert_eq!(
            executor.document.get_page(&page).unwrap().root_blocks.len(),
            roots_before
        );
    }
}

#[test]
fn content_key_completion_persistent_down_enter_selects_nondefault_without_split() {
    let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
    let page = PageKey::from_name("default");
    let source = executor
        .document
        .create_block_with_text("Source\ntags:: x\nalias:: y");
    executor.document.add_root_block_to_page(&page, source);
    let target = executor.document.create_block_with_text("Heading\n\nTail");
    executor.document.add_root_block_to_page(&page, target);
    crate::core::commands::test_helpers::set_cursor(&mut executor, target, "Heading\n".len());
    let roots_before = executor.document.get_page(&page).unwrap().root_blocks.len();
    let mut keymap = Keymap::arrow_first();
    let mut autocomplete_ui = crate::ui::autocomplete::PageLinkAutocompleteUiState::new();
    for ch in [':', ':'] {
        dispatch_crossterm_key_through_root_for_test(
            crossterm::event::KeyEvent::new(
                crossterm::event::KeyCode::Char(ch),
                crossterm::event::KeyModifiers::NONE,
            ),
            &mut keymap,
            &mut executor,
            &mut runtime,
            &mut autocomplete_ui,
            &config,
        );
    }
    for code in [
        crossterm::event::KeyCode::Down,
        crossterm::event::KeyCode::Up,
        crossterm::event::KeyCode::Down,
        crossterm::event::KeyCode::Enter,
    ] {
        dispatch_crossterm_key_through_root_for_test(
            crossterm::event::KeyEvent::new(code, crossterm::event::KeyModifiers::NONE),
            &mut keymap,
            &mut executor,
            &mut runtime,
            &mut autocomplete_ui,
            &config,
        );
    }
    assert_eq!(
        executor.document.get_block(&target).unwrap().text_content(),
        "Heading\ntags:: \nTail"
    );
    assert_eq!(
        executor.document.get_page(&page).unwrap().root_blocks.len(),
        roots_before
    );
}

#[test]
fn file_backed_unicode_content_completion_undo_redo_save_and_reload_roundtrip() {
    let workspace = tempfile::tempdir().unwrap();
    let pages = workspace.path().join("pages");
    std::fs::create_dir_all(&pages).unwrap();
    let config = AppConfig::default();
    let page = PageKey::from_name("Roundtrip");
    let mut document = crate::core::document::Document::new();
    document.get_or_create_page("Roundtrip".into());
    let source = document.create_block_with_text("Source\nstatus:: café");
    document.add_root_block_to_page(&page, source);
    let target = document.create_block_with_text("Résumé 🧭\n\nKeep 猫\nTail");
    document.add_root_block_to_page(&page, target);
    crate::core::persistence::save_page(&mut document, &page, workspace.path(), &config).unwrap();

    let (mut executor, mut runtime, _) = test_runtime_state_and_executor();
    executor.document = crate::core::persistence::load_document(workspace.path(), &config).unwrap();
    let source = executor
        .document
        .blocks()
        .find(|b| b.text_content().starts_with("Source"))
        .unwrap()
        .id;
    let target = executor
        .document
        .blocks()
        .find(|b| b.text_content().starts_with("Résumé"))
        .unwrap()
        .id;
    executor.view_mode = crate::core::view_mode::ViewMode::single_page(page.clone());
    crate::core::commands::test_helpers::set_cursor(&mut executor, target, "Résumé 🧭\n".len());
    let link_index = executor.link_index().clone();
    link_index
        .borrow_mut()
        .rebuild_from_document(&executor.document);
    let mut keymap = Keymap::arrow_first();
    let mut autocomplete_ui = crate::ui::autocomplete::PageLinkAutocompleteUiState::new();
    for ch in "::sta".chars() {
        dispatch_crossterm_key_through_root_for_test(
            crossterm::event::KeyEvent::new(
                crossterm::event::KeyCode::Char(ch),
                crossterm::event::KeyModifiers::NONE,
            ),
            &mut keymap,
            &mut executor,
            &mut runtime,
            &mut autocomplete_ui,
            &config,
        );
    }
    dispatch_crossterm_key_through_root_for_test(
        crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::Enter,
            crossterm::event::KeyModifiers::NONE,
        ),
        &mut keymap,
        &mut executor,
        &mut runtime,
        &mut autocomplete_ui,
        &config,
    );
    let completed = "Résumé 🧭\nstatus:: \nKeep 猫\nTail";
    assert_eq!(
        executor.document.get_block(&target).unwrap().text_content(),
        completed
    );
    assert!(executor.document.get_page(&page).unwrap().dirty);
    let editor_mode = executor.editor_mode();
    let cursor = editor_mode.cursor().unwrap();
    assert_eq!(cursor.block_id, target);
    assert_eq!(cursor.byte_offset, "Résumé 🧭\nstatus:: ".len());
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(
        executor.document.get_block(&target).unwrap().text_content(),
        "Résumé 🧭\n::sta\nKeep 猫\nTail"
    );
    assert!(executor.execute(Command::Redo).success);
    assert_eq!(
        executor.document.get_block(&target).unwrap().text_content(),
        completed
    );
    assert!(executor.execute(Command::Undo).success);
    assert_eq!(
        executor.document.get_block(&target).unwrap().text_content(),
        "Résumé 🧭\n::sta\nKeep 猫\nTail"
    );
    assert!(executor.execute(Command::Redo).success);
    crate::core::persistence::save_page(&mut executor.document, &page, workspace.path(), &config)
        .unwrap();
    let page_file = pages.join("Roundtrip.md");
    let markdown = std::fs::read_to_string(&page_file).unwrap();
    assert_eq!(
        markdown,
        crate::core::document::LineEnding::platform_native()
            .apply("- Source\n  status:: café\n- Résumé 🧭\n  status:: \n  Keep 猫\n  Tail\n")
    );
    let reloaded = crate::core::persistence::load_document(workspace.path(), &config).unwrap();
    let ordered = reloaded
        .get_page(&page)
        .unwrap()
        .root_blocks
        .iter()
        .map(|id| reloaded.get_block(id).unwrap().text_content())
        .collect::<Vec<_>>();
    assert_eq!(ordered, ["Source\nstatus:: café", completed]);
    let _ = source;
}

fn dispatch_due_dialog_key_through_root_priority(
    key: &NormalizedKey,
    executor: &mut CommandExecutor,
    runtime: &mut AppRuntimeState,
    config: &AppConfig,
) {
    dispatch_task_dialog_key_through_root_priority(key, executor, runtime, config);
}

fn dispatch_task_dialog_key_through_root_priority(
    key: &NormalizedKey,
    executor: &mut CommandExecutor,
    runtime: &mut AppRuntimeState,
    config: &AppConfig,
) {
    let mut workspace_state = crate::core::workspace_state::WorkspaceState::default();
    let mut quick_open = QuickOpenState::new(20);
    let mut rename_page_dialog = RenamePageDialogState::new();
    let mut delete_page_dialog = DeletePageDialogState::new();
    let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
    let mut workspace_switcher = WorkspaceSwitcherState::new();
    let mut pending_workspace_switch = None;
    let mut should_quit = false;
    let mut keymap = Keymap::arrow_first();
    let handled = {
        let mut context = crate::app::runtime::input_dispatch::dialogs::DialogDispatchContext {
            executor,
            config,
            runtime_state: runtime,
            workspace_state: &mut workspace_state,
            quick_open: &mut quick_open,
            workspace_dir: Path::new("/tmp"),
            workspace_state_path: Path::new("/tmp/state.toml"),
            rename_page_dialog: &mut rename_page_dialog,
            delete_page_dialog: &mut delete_page_dialog,
            move_page_dialog: &mut move_page_dialog,
            workspace_switcher: &mut workspace_switcher,
            pending_workspace_switch: &mut pending_workspace_switch,
            should_quit: &mut should_quit,
        };
        crate::app::runtime::input_dispatch::dialogs::dispatch_dialog_key_event_with_keymap(
            key,
            &keymap,
            &mut context,
        )
    };
    if !handled {
        dispatch_actual_key_for_test(key.clone(), &mut keymap, executor, runtime, config);
    }
}

fn dispatch_task_priority_key_through_root_priority(
    key: &NormalizedKey,
    executor: &mut CommandExecutor,
    runtime: &mut AppRuntimeState,
    config: &AppConfig,
) {
    dispatch_task_dialog_key_through_root_priority(key, executor, runtime, config);
}

#[test]
fn live_code_copy_shortcut_is_available_for_inline_edit_outside_code_and_select() {
    use crate::core::commands::{Command, EditorMode};
    use crate::core::cursor::Cursor;

    let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
    let block_id = executor.active_block_id().unwrap();
    let source = "outside `snippet`";
    let clipboard_text = Rc::new(RefCell::new("unchanged".to_string()));
    set_test_backend(Box::new(SharedChooserClipboard {
        text: clipboard_text.clone(),
        fail_set: false,
    }));
    executor.document.get_block_mut(&block_id).unwrap().text =
        crate::core::text::TextBuffer::from_str(source);
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(block_id, 0),
        char_selection: None,
    });
    let context = crate::ui::tui::KeymapContext::from_executor(&executor, false, false, false);
    assert!(
        Keymap::arrow_first()
            .available_bindings_with_full_context(&context)
            .iter()
            .any(|binding| binding.action == KeyAction::Command(Command::CopyCodeBlockToClipboard))
    );

    let mut keymap = Keymap::arrow_first();
    dispatch_actual_key_for_test(
        NormalizedKey::new(NormalizedKeyCode::Char('k'), NormalizedModifiers::ctrl()),
        &mut keymap,
        &mut executor,
        &mut runtime,
        &config,
    );
    let pending = keymap
        .get_pending_info(&executor.view_mode)
        .expect("Which-Key hint should remain available after Ctrl+K");
    assert!(
        pending
            .available_keys
            .iter()
            .any(|(keys, _)| keys.contains('k'))
    );
    dispatch_actual_key_for_test(
        NormalizedKey::bare(NormalizedKeyCode::Char('k')),
        &mut keymap,
        &mut executor,
        &mut runtime,
        &config,
    );
    assert!(runtime.code_copy_chooser.is_none());
    assert_eq!(clipboard_text.borrow().as_str(), "snippet");

    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(block_id),
        multi_block_selection: None,
        table_row_selection: None,
    });
    let context = crate::ui::tui::KeymapContext::from_executor(&executor, false, false, false);
    assert!(
        Keymap::arrow_first()
            .available_bindings_with_full_context(&context)
            .iter()
            .any(|binding| binding.action == KeyAction::Command(Command::CopyCodeBlockToClipboard))
    );
    *clipboard_text.borrow_mut() = "before Select route".to_string();
    let mut keymap = Keymap::arrow_first();
    dispatch_actual_key_for_test(
        NormalizedKey::new(NormalizedKeyCode::Char('k'), NormalizedModifiers::ctrl()),
        &mut keymap,
        &mut executor,
        &mut runtime,
        &config,
    );
    let pending = keymap
        .get_pending_info(&executor.view_mode)
        .expect("Which-Key hint should remain available after Ctrl+K");
    assert!(
        pending
            .available_keys
            .iter()
            .any(|(keys, _)| keys.contains('k'))
    );
    dispatch_actual_key_for_test(
        NormalizedKey::bare(NormalizedKeyCode::Char('k')),
        &mut keymap,
        &mut executor,
        &mut runtime,
        &config,
    );
    assert!(runtime.code_copy_chooser.is_none());
    assert_eq!(clipboard_text.borrow().as_str(), "snippet");
    clear_test_backend();
}

#[test]
fn live_code_copy_at_inline_eof_opens_chooser_without_changing_clipboard() {
    use crate::core::commands::EditorMode;
    use crate::core::cursor::Cursor;

    let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
    let block_id = executor.active_block_id().unwrap();
    let source = "`one` and `two`";
    let clipboard_text = Rc::new(RefCell::new("preserve until confirmation".to_string()));
    set_test_backend(Box::new(SharedChooserClipboard {
        text: clipboard_text.clone(),
        fail_set: false,
    }));
    executor.document.get_block_mut(&block_id).unwrap().text =
        crate::core::text::TextBuffer::from_str(source);
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(block_id, source.len()),
        char_selection: None,
    });

    let mut keymap = Keymap::arrow_first();
    dispatch_actual_key_for_test(
        NormalizedKey::new(NormalizedKeyCode::Char('k'), NormalizedModifiers::ctrl()),
        &mut keymap,
        &mut executor,
        &mut runtime,
        &config,
    );
    dispatch_actual_key_for_test(
        NormalizedKey::bare(NormalizedKeyCode::Char('k')),
        &mut keymap,
        &mut executor,
        &mut runtime,
        &config,
    );

    assert!(runtime.code_copy_chooser.is_some());
    assert_eq!(
        clipboard_text.borrow().as_str(),
        "preserve until confirmation"
    );
    clear_test_backend();
}

#[test]
fn confirming_empty_code_chooser_entry_preserves_clipboard() {
    use crate::core::commands::EditorMode;
    use crate::core::cursor::Cursor;

    let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
    let block_id = executor.active_block_id().unwrap();
    let source = "```\n```\n and `valid`";
    executor.document.get_block_mut(&block_id).unwrap().text =
        crate::core::text::TextBuffer::from_str(source);
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(block_id, source.find(" and").unwrap()),
        char_selection: None,
    });
    assert_eq!(crate::core::code_block::code_occurrences(source).len(), 2);
    runtime.code_copy_chooser =
        crate::ui::code_copy_chooser::CodeCopyChooserState::new(block_id, source);
    assert_eq!(
        runtime.code_copy_chooser.as_ref().unwrap().entries()[0].payload,
        ""
    );

    let clipboard_text = Rc::new(RefCell::new("preserve".to_string()));
    set_test_backend(Box::new(SharedChooserClipboard {
        text: clipboard_text.clone(),
        fail_set: false,
    }));
    dispatch_code_chooser_key_for_test(
        NormalizedKey::bare(NormalizedKeyCode::Enter),
        &mut executor,
        &mut runtime,
        &config,
    );
    assert_eq!(clipboard_text.borrow().as_str(), "preserve");
    let alert = executor.status_alert().expect("empty entry should warn");
    assert_eq!(
        alert.level,
        crate::core::commands::StatusAlertLevel::Warning
    );
    assert_eq!(alert.message, "Code occurrence is empty.");
    clear_test_backend();
}

#[test]
fn runtime_code_copy_chooser_opens_for_edit_and_select_and_confirms_selected_payload() {
    use crate::core::commands::{Command, EditorMode};
    use crate::core::cursor::Cursor;

    let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
    let block_id = executor.editor_mode().cursor().unwrap().block_id;
    let source = "[[Target]] `first` then `second` outside";
    executor.document.get_block_mut(&block_id).unwrap().text =
        crate::core::text::TextBuffer::from_str(source);
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(block_id, source.len() - 1),
        char_selection: None,
    });
    let _ = dispatch_key_action_for_test(
        KeyAction::Command(Command::CopyCodeBlockToClipboard),
        &mut executor,
        &mut runtime,
        &config,
    );
    let chooser = runtime
        .code_copy_chooser
        .as_ref()
        .expect("Edit opens chooser");
    assert_eq!(chooser.entries().len(), 2);
    assert_eq!(chooser.entries()[0].payload, "first");
    assert_eq!(chooser.entries()[1].payload, "second");

    let clipboard_text = Rc::new(RefCell::new("unchanged".to_string()));
    set_test_backend(Box::new(SharedChooserClipboard {
        text: clipboard_text.clone(),
        fail_set: false,
    }));
    dispatch_code_chooser_key_for_test(
        NormalizedKey::bare(NormalizedKeyCode::Down),
        &mut executor,
        &mut runtime,
        &config,
    );
    assert_eq!(clipboard_text.borrow().as_str(), "unchanged");
    dispatch_code_chooser_key_for_test(
        NormalizedKey::bare(NormalizedKeyCode::Enter),
        &mut executor,
        &mut runtime,
        &config,
    );
    assert_eq!(clipboard_text.borrow().as_str(), "second");
    assert!(runtime.code_copy_chooser.is_none());
    clear_test_backend();

    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(block_id),
        multi_block_selection: None,
        table_row_selection: None,
    });
    let _ = dispatch_key_action_for_test(
        KeyAction::Command(Command::CopyCodeBlockToClipboard),
        &mut executor,
        &mut runtime,
        &config,
    );
    assert!(runtime.code_copy_chooser.is_some(), "Select opens chooser");
    dispatch_code_chooser_key_for_test(
        NormalizedKey::bare(NormalizedKeyCode::Escape),
        &mut executor,
        &mut runtime,
        &config,
    );
    assert!(runtime.code_copy_chooser.is_none());
}

#[test]
fn template_picker_filters_clears_then_closes_and_applies_selected_template() {
    use crate::core::commands::EditorMode;
    use crate::core::cursor::Cursor;
    use crate::core::document::{Page, PageKey};
    use crate::core::view_mode::ViewMode;

    let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
    let target_page = PageKey::from_name("Target");
    executor
        .document
        .insert_page(Page::new("Target".to_owned()));
    let active = executor.document.create_block_with_text("");
    executor
        .document
        .add_root_block_to_page(&target_page, active);
    executor.view_mode = ViewMode::SinglePage(target_page);
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(active, 0),
        char_selection: None,
    });
    let source_page = PageKey::from_name("Template Source");
    executor
        .document
        .insert_page(Page::new("Template Source".to_owned()));
    let container = executor
        .document
        .create_block_with_text("template:: Greeting");
    executor
        .document
        .add_root_block_to_page(&source_page, container);
    let body = executor
        .document
        .create_block_with_text("First <% cursor %>");
    executor.document.set_parent(&body, Some(container));
    let second = executor.document.create_block_with_text("template:: Zulu");
    executor
        .document
        .add_root_block_to_page(&source_page, second);
    let second_body = executor
        .document
        .create_block_with_text("Second <% invalid %>");
    executor.document.set_parent(&second_body, Some(second));
    let mut keymap = Keymap::arrow_first();
    let context = crate::ui::tui::KeymapContext::from_executor(&executor, false, false, false);
    let prefix = keymap.map_with_full_context(
        &NormalizedKey::from_crossterm(crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::Char('k'),
            crossterm::event::KeyModifiers::CONTROL,
        )),
        &context,
    );
    assert_eq!(prefix, KeyAction::None);
    let action =
        keymap.map_with_full_context(&NormalizedKey::bare(NormalizedKeyCode::Char('i')), &context);
    assert_eq!(action, KeyAction::OpenTemplatePicker);
    let (outcome, _, _, _) =
        dispatch_key_action_for_test(action, &mut executor, &mut runtime, &config);
    assert!(matches!(outcome, CommandDispatchOutcome::Handled));
    assert!(runtime.template_picker.is_some());

    dispatch_code_chooser_key_for_test(
        NormalizedKey::bare(NormalizedKeyCode::Char('g')),
        &mut executor,
        &mut runtime,
        &config,
    );
    assert_eq!(runtime.template_picker.as_ref().unwrap().filter(), "g");
    dispatch_code_chooser_key_for_test(
        NormalizedKey::bare(NormalizedKeyCode::Escape),
        &mut executor,
        &mut runtime,
        &config,
    );
    assert!(
        runtime.template_picker.is_some(),
        "first Escape clears the filter"
    );
    assert!(
        runtime
            .template_picker
            .as_ref()
            .unwrap()
            .filter()
            .is_empty()
    );
    dispatch_code_chooser_key_for_test(
        NormalizedKey::bare(NormalizedKeyCode::Down),
        &mut executor,
        &mut runtime,
        &config,
    );
    assert_eq!(runtime.template_picker.as_ref().unwrap().selected(), 1);

    dispatch_code_chooser_key_for_test(
        NormalizedKey::bare(NormalizedKeyCode::Enter),
        &mut executor,
        &mut runtime,
        &config,
    );
    assert!(runtime.template_picker.is_none());
    assert!(
        executor
            .document
            .blocks()
            .any(|block| block.text_content().starts_with("Second "))
    );
    assert_eq!(executor.undo_stack_len(), 1);
    assert!(executor.status_alert().is_none());
    assert_eq!(
        runtime.flash_message.as_deref(),
        Some("The template contains an invalid placeholder")
    );
    assert!(executor.document.get_block(&active).is_none());
}

#[test]
fn picker_confirmation_resolves_ordinal_after_file_backed_source_reload() {
    use crate::core::commands::EditorMode;
    use crate::core::cursor::Cursor;
    use crate::core::document::{Page, PageKey};
    use crate::core::view_mode::ViewMode;

    let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
    let target_page = PageKey::from_name("Target");
    executor
        .document
        .insert_page(Page::new("Target".to_owned()));
    let active = executor.document.create_block_with_text("anchor");
    executor
        .document
        .add_root_block_to_page(&target_page, active);
    executor.view_mode = ViewMode::SinglePage(target_page.clone());
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(active, 6),
        char_selection: None,
    });

    let source_page = PageKey::from_name("Template Source");
    executor
        .document
        .insert_page(Page::new("Template Source".to_owned()));
    let first = executor
        .document
        .create_block_with_text("template:: Weekly");
    executor
        .document
        .add_root_block_to_page(&source_page, first);
    let first_body = executor.document.create_block_with_text("First body");
    executor.document.set_parent(&first_body, Some(first));
    let second = executor
        .document
        .create_block_with_text("template:: Weekly");
    executor
        .document
        .add_root_block_to_page(&source_page, second);
    let second_body = executor.document.create_block_with_text("Second body");
    executor.document.set_parent(&second_body, Some(second));

    let workspace = tempfile::tempdir().unwrap();
    crate::core::persistence::save_page(
        &mut executor.document,
        &source_page,
        workspace.path(),
        &config,
    )
    .unwrap();
    let source = executor.document.get_page(&source_page).unwrap();
    let path = crate::core::persistence::page_file_path(
        &source_page,
        &source.display_name,
        workspace.path(),
        &config.persistence,
        false,
    )
    .unwrap();
    dispatch_key_action_for_test(
        KeyAction::OpenTemplatePicker,
        &mut executor,
        &mut runtime,
        &config,
    );
    assert_eq!(
        runtime
            .template_picker
            .as_ref()
            .unwrap()
            .selected_reference()
            .unwrap()
            .ordinal,
        1
    );

    std::fs::write(&path, "- template:: Weekly\n  - Second body\n").unwrap();
    let reload = crate::core::reload::reload_page(
        &mut executor.document,
        &source_page,
        workspace.path(),
        None,
        &config,
    )
    .unwrap();
    assert!(reload.blocks_added > 0);
    dispatch_code_chooser_key_for_test(
        NormalizedKey::bare(NormalizedKeyCode::Enter),
        &mut executor,
        &mut runtime,
        &config,
    );

    let roots = &executor
        .document
        .get_page(&target_page)
        .unwrap()
        .root_blocks;
    assert!(
        roots
            .iter()
            .any(|id| executor.document.get_block(id).unwrap().text_content() == "Second body")
    );
    assert!(
        !roots
            .iter()
            .any(|id| executor.document.get_block(id).unwrap().text_content() == "First body")
    );
    assert!(runtime.flash_message.is_none());
}

#[test]
fn picker_enter_warns_when_external_reload_removes_all_selected_name_templates() {
    use crate::core::commands::EditorMode;
    use crate::core::cursor::Cursor;
    use crate::core::document::{Page, PageKey};
    use crate::core::view_mode::ViewMode;

    let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
    let target = PageKey::from_name("Target");
    executor.document.insert_page(Page::new("Target".into()));
    let anchor = executor.document.create_block_with_text("anchor");
    executor.document.add_root_block_to_page(&target, anchor);
    executor.view_mode = ViewMode::SinglePage(target.clone());
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(anchor, 6),
        char_selection: None,
    });
    let source = PageKey::from_name("Template Source");
    executor
        .document
        .insert_page(Page::new("Template Source".into()));
    for text in ["First body", "Second body"] {
        let container = executor
            .document
            .create_block_with_text("template:: Weekly");
        executor.document.add_root_block_to_page(&source, container);
        let body = executor.document.create_block_with_text(text);
        executor.document.set_parent(&body, Some(container));
    }
    let workspace = tempfile::tempdir().unwrap();
    crate::core::persistence::save_page(&mut executor.document, &source, workspace.path(), &config)
        .unwrap();
    let page = executor.document.get_page(&source).unwrap();
    let path = crate::core::persistence::page_file_path(
        &source,
        &page.display_name,
        workspace.path(),
        &config.persistence,
        false,
    )
    .unwrap();
    dispatch_key_action_for_test(
        KeyAction::OpenTemplatePicker,
        &mut executor,
        &mut runtime,
        &config,
    );
    let undo_count = executor.undo_stack_len();
    let target_roots = executor
        .document
        .get_page(&target)
        .unwrap()
        .root_blocks
        .clone();
    std::fs::write(&path, "- unrelated content\n").unwrap();
    crate::core::reload::reload_page(
        &mut executor.document,
        &source,
        workspace.path(),
        None,
        &config,
    )
    .unwrap();
    dispatch_code_chooser_key_for_test(
        NormalizedKey::bare(NormalizedKeyCode::Enter),
        &mut executor,
        &mut runtime,
        &config,
    );
    assert!(runtime.template_picker.is_none());
    assert_eq!(
        executor.document.get_page(&target).unwrap().root_blocks,
        target_roots
    );
    assert_eq!(executor.undo_stack_len(), undo_count);
    assert_eq!(
        runtime.flash_message.as_deref(),
        Some("The selected template is no longer available")
    );
    assert!(executor.status_alert().is_none());
    assert!(
        !executor
            .document
            .blocks()
            .any(|block| block.text_content() == "First body"
                || block.text_content() == "Second body")
    );
}

#[test]
fn picker_enter_applies_selected_template_after_unchanged_external_reload() {
    use crate::core::commands::EditorMode;
    use crate::core::cursor::Cursor;
    use crate::core::document::{Page, PageKey};
    use crate::core::view_mode::ViewMode;

    let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
    let target = PageKey::from_name("Target");
    executor.document.insert_page(Page::new("Target".into()));
    let anchor = executor.document.create_block_with_text("anchor");
    executor.document.add_root_block_to_page(&target, anchor);
    executor.view_mode = ViewMode::SinglePage(target.clone());
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(anchor, 6),
        char_selection: None,
    });
    let source = PageKey::from_name("Template Source");
    executor
        .document
        .insert_page(Page::new("Template Source".into()));
    for text in ["First body", "Second body"] {
        let container = executor
            .document
            .create_block_with_text("template:: Weekly");
        executor.document.add_root_block_to_page(&source, container);
        let body = executor.document.create_block_with_text(text);
        executor.document.set_parent(&body, Some(container));
    }
    let workspace = tempfile::tempdir().unwrap();
    crate::core::persistence::save_page(&mut executor.document, &source, workspace.path(), &config)
        .unwrap();
    dispatch_key_action_for_test(
        KeyAction::OpenTemplatePicker,
        &mut executor,
        &mut runtime,
        &config,
    );
    let reload = crate::core::reload::reload_page(
        &mut executor.document,
        &source,
        workspace.path(),
        None,
        &config,
    )
    .unwrap();
    assert!(reload.blocks_added > 0);
    dispatch_code_chooser_key_for_test(
        NormalizedKey::bare(NormalizedKeyCode::Enter),
        &mut executor,
        &mut runtime,
        &config,
    );
    assert!(runtime.template_picker.is_none());
    let roots = &executor.document.get_page(&target).unwrap().root_blocks;
    assert_eq!(roots.len(), 2);
    assert_eq!(roots[0], anchor);
    assert_eq!(
        executor
            .document
            .get_block(&roots[1])
            .unwrap()
            .text_content(),
        "First body"
    );
    assert_eq!(executor.undo_stack_len(), 1);
    assert!(runtime.flash_message.is_none());
    assert!(executor.status_alert().is_none());
}

#[test]
fn empty_template_picker_enter_is_a_noop_and_keeps_picker_open() {
    let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
    runtime.template_picker = Some(crate::ui::template_picker::TemplatePickerState::new(
        &executor.document,
    ));
    let block_count = executor.document.blocks().count();
    let undo_count = executor.undo_stack_len();

    dispatch_code_chooser_key_for_test(
        NormalizedKey::bare(NormalizedKeyCode::Enter),
        &mut executor,
        &mut runtime,
        &config,
    );

    assert!(runtime.template_picker.is_some());
    assert_eq!(executor.document.blocks().count(), block_count);
    assert_eq!(executor.undo_stack_len(), undo_count);
    assert!(executor.status_alert().is_none());
    dispatch_code_chooser_key_for_test(
        NormalizedKey::bare(NormalizedKeyCode::Escape),
        &mut executor,
        &mut runtime,
        &config,
    );
    assert!(runtime.template_picker.is_none());
}

#[test]
fn terminal_paste_is_ignored_while_template_picker_is_open() {
    let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
    let block = executor.active_block_id().unwrap();
    let original = executor.document.get_block(&block).unwrap().text_content();
    runtime.template_picker = Some(crate::ui::template_picker::TemplatePickerState::new(
        &executor.document,
    ));
    let mut keymap = Keymap::arrow_first();
    let mut quick_open = QuickOpenState::new(20);
    let mut command_list = CommandListState::new();
    let mut workspace_switcher = WorkspaceSwitcherState::new();
    let mut rename_page_dialog = RenamePageDialogState::new();
    let mut delete_page_dialog = DeletePageDialogState::new();
    let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
    let mut should_render = false;

    let outcome = dispatch_terminal_paste(
        "must not reach the editor".to_owned(),
        &mut keymap,
        &mut executor,
        &mut runtime,
        &mut quick_open,
        &mut command_list,
        &mut workspace_switcher,
        &mut rename_page_dialog,
        &mut delete_page_dialog,
        &mut move_page_dialog,
        &[],
        Path::new("/tmp"),
        &config,
        None,
        40,
        &mut should_render,
    );

    assert!(matches!(outcome, CommandDispatchOutcome::Handled));
    assert_eq!(
        executor.document.get_block(&block).unwrap().text_content(),
        original
    );
    assert_eq!(executor.undo_stack_len(), 0);
    assert!(runtime.template_picker.is_some());
}

#[test]
fn runtime_code_copy_chooser_rejects_deleted_source_and_clipboard_failure() {
    use crate::core::commands::{Command, EditorMode};
    use crate::core::cursor::Cursor;

    let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
    let block_id = executor.editor_mode().cursor().unwrap().block_id;
    let source = "`first` and `second` outside";
    executor.document.get_block_mut(&block_id).unwrap().text =
        crate::core::text::TextBuffer::from_str(source);
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(block_id, source.len() - 1),
        char_selection: None,
    });
    let _ = dispatch_key_action_for_test(
        KeyAction::Command(Command::CopyCodeBlockToClipboard),
        &mut executor,
        &mut runtime,
        &config,
    );

    let clipboard_text = Rc::new(RefCell::new("preserve".to_string()));
    set_test_backend(Box::new(SharedChooserClipboard {
        text: clipboard_text.clone(),
        fail_set: false,
    }));
    assert!(executor.document.remove_block(&block_id));
    dispatch_code_chooser_key_for_test(
        NormalizedKey::bare(NormalizedKeyCode::Enter),
        &mut executor,
        &mut runtime,
        &config,
    );
    assert_eq!(clipboard_text.borrow().as_str(), "preserve");
    clear_test_backend();

    let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
    let block_id = executor.editor_mode().cursor().unwrap().block_id;
    let source = "`first` and `second` outside";
    executor.document.get_block_mut(&block_id).unwrap().text =
        crate::core::text::TextBuffer::from_str(source);
    executor.set_editor_mode(EditorMode::Edit {
        cursor: Cursor::new(block_id, source.len() - 1),
        char_selection: None,
    });
    let _ = dispatch_key_action_for_test(
        KeyAction::Command(Command::CopyCodeBlockToClipboard),
        &mut executor,
        &mut runtime,
        &config,
    );
    let clipboard_text = Rc::new(RefCell::new("preserve".to_string()));
    set_test_backend(Box::new(SharedChooserClipboard {
        text: clipboard_text.clone(),
        fail_set: true,
    }));
    dispatch_code_chooser_key_for_test(
        NormalizedKey::bare(NormalizedKeyCode::Enter),
        &mut executor,
        &mut runtime,
        &config,
    );
    assert_eq!(clipboard_text.borrow().as_str(), "preserve");
    clear_test_backend();
}

fn prime_dual_pane_document_mutation_runtime(
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
) -> crate::core::document::BlockId {
    let block_id = executor
        .editor_mode()
        .cursor()
        .expect("default page starts editable")
        .block_id;
    executor
        .document
        .get_block_mut(&block_id)
        .expect("default block exists")
        .insert_text(0, "needle");
    assert!(
        executor
            .execute(Command::OpenCurrentTargetInReferencePane)
            .success
    );
    for (pane_id, scroll_top) in [(PaneId::Primary, 17), (PaneId::Reference, 29)] {
        let mut pane = executor
            .pane_state
            .pane(pane_id)
            .expect("dual pane is installed")
            .clone();
        pane.state.scroll_top = scroll_top;
        assert!(executor.pane_state.set_pane(pane_id, pane));
    }

    let page_key = PageKey::from_name("default");
    runtime_state.viewport.set_scroll_offset(17);
    runtime_state
        .viewport
        .cache_neighborhood(&page_key, vec![block_id]);
    runtime_state
        .reference_pane_render
        .viewport
        .cache_neighborhood(&page_key, vec![block_id]);
    assert!(runtime_state.page_search.open(executor));
    assert!(runtime_state.page_search.insert_char('n', executor));
    assert!(
        runtime_state
            .reference_pane_render
            .page_search
            .open(executor)
    );
    assert!(
        runtime_state
            .reference_pane_render
            .page_search
            .insert_char('n', executor)
    );
    block_id
}

fn assert_dual_pane_document_mutation_refresh(
    executor: &CommandExecutor,
    runtime_state: &AppRuntimeState,
    active_matches: usize,
    inactive_matches: usize,
    expected_primary_scroll: Option<usize>,
) {
    assert!(!runtime_state.viewport.has_cached_neighborhood());
    assert!(
        !runtime_state
            .reference_pane_render
            .viewport
            .has_cached_neighborhood()
    );
    assert_eq!(runtime_state.page_search.match_count(), active_matches);
    assert_eq!(
        runtime_state
            .reference_pane_render
            .page_search
            .match_count(),
        inactive_matches
    );
    if let Some(expected_primary_scroll) = expected_primary_scroll {
        assert_eq!(
            executor.pane_state.primary().state.scroll_top,
            expected_primary_scroll
        );
    }
    assert_eq!(
        executor
            .pane_state
            .reference()
            .expect("reference pane")
            .state
            .scroll_top,
        29
    );
}

fn dispatch_pck10(
    command: Command,
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
    config: &AppConfig,
) {
    let mut quick_open = QuickOpenState::new(20);
    let mut rename_page_dialog = RenamePageDialogState::new();
    let mut delete_page_dialog = DeletePageDialogState::new();
    let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
    let mut should_render = false;
    assert!(matches!(
        dispatch_command_action(
            command,
            executor,
            runtime_state,
            &mut quick_open,
            &mut rename_page_dialog,
            &mut delete_page_dialog,
            &mut move_page_dialog,
            Path::new("/tmp"),
            config,
            None,
            40,
            &mut should_render,
        ),
        CommandDispatchOutcome::Handled
    ));
    assert!(should_render);
}

#[test]
fn pck10_runtime_reconciles_active_missing_page_only() {
    let (mut executor, mut runtime_state, config) = test_runtime_state_and_executor();
    let source = prime_dual_pane_document_mutation_runtime(&mut executor, &mut runtime_state);
    let page = PageKey::from_name("default");
    runtime_state
        .viewport
        .cache_neighborhood(&page, vec![source]);
    runtime_state
        .reference_pane_render
        .viewport
        .cache_neighborhood(&page, vec![source]);
    dispatch_pck10(
        Command::OpenActionableTarget,
        &mut executor,
        &mut runtime_state,
        &config,
    );
    assert!(runtime_state.viewport.has_cached_neighborhood());
    runtime_state
        .viewport
        .cache_neighborhood(&page, vec![source]);
    runtime_state
        .reference_pane_render
        .viewport
        .cache_neighborhood(&page, vec![source]);

    executor
        .document
        .get_block_mut(&source)
        .unwrap()
        .insert_text(0, "[[Missing Active]] ");
    executor.set_editor_mode(crate::core::commands::EditorMode::Edit {
        cursor: crate::core::cursor::Cursor::new(source, 3),
        char_selection: None,
    });
    dispatch_pck10(
        Command::OpenActionableTarget,
        &mut executor,
        &mut runtime_state,
        &config,
    );
    assert_eq!(
        executor.current_view_target(),
        crate::core::view_state::ViewTarget::SinglePage(PageKey::from_name("Missing Active"))
    );
    assert!(matches!(
        executor.editor_mode(),
        crate::core::commands::EditorMode::Select {
            selected_block: None,
            ..
        }
    ));
    assert!(!runtime_state.viewport.has_cached_neighborhood());
    assert!(
        !runtime_state
            .reference_pane_render
            .viewport
            .has_cached_neighborhood()
    );
}

#[test]
fn pck10_runtime_reconciles_reference_missing_page_only() {
    let (mut executor, mut runtime_state, config) = test_runtime_state_and_executor();
    let source = prime_dual_pane_document_mutation_runtime(&mut executor, &mut runtime_state);
    let active_target = executor.current_view_target();
    executor
        .document
        .get_block_mut(&source)
        .unwrap()
        .insert_text(0, "[[Missing Reference]] ");
    executor.set_editor_mode(crate::core::commands::EditorMode::Edit {
        cursor: crate::core::cursor::Cursor::new(source, 3),
        char_selection: None,
    });
    dispatch_pck10(
        Command::OpenActionableTargetInReferencePane,
        &mut executor,
        &mut runtime_state,
        &config,
    );
    assert_eq!(executor.current_view_target(), active_target);
    assert_eq!(
        executor.pane_state.reference().unwrap().target,
        crate::core::view_state::ViewTarget::SinglePage(PageKey::from_name("Missing Reference"))
    );
    assert!(matches!(
        executor.pane_state.reference().unwrap().state.editor_mode,
        crate::core::commands::EditorMode::Select {
            selected_block: None,
            ..
        }
    ));
    assert!(!runtime_state.viewport.has_cached_neighborhood());
    assert!(
        !runtime_state
            .reference_pane_render
            .viewport
            .has_cached_neighborhood()
    );
}

#[test]
fn test_dispatch_command_list_key_event_filters_and_executes_selected_command() {
    let (mut executor, mut runtime_state, config) = test_runtime_state_and_executor();
    let mut keymap = Keymap::arrow_first();
    let mut quick_open = QuickOpenState::new(20);
    let mut command_list = CommandListState::new();
    let mut workspace_switcher = WorkspaceSwitcherState::new();
    let mut rename_page_dialog = RenamePageDialogState::new();
    let mut delete_page_dialog = DeletePageDialogState::new();
    let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
    let mut should_render = false;

    command_list.open(vec![
        crate::ui::command_list::CommandListEntry::section_header("Global".to_string()),
        crate::ui::command_list::CommandListEntry::binding_action(
            "Quick Open".to_string(),
            "Ctrl+P".to_string(),
            KeyAction::OpenQuickOpen,
        ),
        crate::ui::command_list::CommandListEntry::binding_action(
            "Workspace".to_string(),
            "Alt+O".to_string(),
            KeyAction::OpenWorkspaceSwitcher,
        ),
    ]);
    for c in ['q', 'u', 'i', 'c', 'k'] {
        command_list.insert_filter_char(c);
    }
    assert_eq!(
        command_list.selected_action(),
        Some(KeyAction::OpenQuickOpen)
    );

    let outcome = dispatch_command_list_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Enter),
        &mut keymap,
        &mut executor,
        &mut runtime_state,
        &mut quick_open,
        &mut command_list,
        &mut workspace_switcher,
        &mut rename_page_dialog,
        &mut delete_page_dialog,
        &mut move_page_dialog,
        &[],
        Path::new("/tmp"),
        &config,
        None,
        40,
        &mut should_render,
    );
    assert!(matches!(outcome, CommandDispatchOutcome::Handled));

    assert!(!command_list.is_open());
    assert!(quick_open.is_open());
}

#[test]
fn pck13_command_list_enter_executes_selected_empty_key_action() {
    let (mut executor, mut runtime_state, config) = test_runtime_state_and_executor();
    let mut keymap = Keymap::arrow_first();
    let mut quick_open = QuickOpenState::new(20);
    let mut command_list = CommandListState::new();
    let mut workspace_switcher = WorkspaceSwitcherState::new();
    let mut rename_page_dialog = RenamePageDialogState::new();
    let mut delete_page_dialog = DeletePageDialogState::new();
    let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
    let mut should_render = false;

    command_list.open(vec![
        crate::ui::command_list::CommandListEntry::section_header("Global".to_string()),
        crate::ui::command_list::CommandListEntry::binding_action(
            "Quick Open".to_string(),
            String::new(),
            KeyAction::OpenQuickOpen,
        ),
    ]);

    let outcome = dispatch_command_list_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Enter),
        &mut keymap,
        &mut executor,
        &mut runtime_state,
        &mut quick_open,
        &mut command_list,
        &mut workspace_switcher,
        &mut rename_page_dialog,
        &mut delete_page_dialog,
        &mut move_page_dialog,
        &[],
        Path::new("/tmp"),
        &config,
        None,
        40,
        &mut should_render,
    );

    assert!(matches!(outcome, CommandDispatchOutcome::Handled));
    assert!(!command_list.is_open());
    assert!(quick_open.is_open());
}

#[test]
fn pck6_command_list_owner_consumes_configured_prefix_without_pending_presentation() {
    let (mut executor, mut runtime_state, config) = test_runtime_state_and_executor();
    let keymap_config: KeymapConfig = toml::from_str(
        r#"
[keymap]
disable_defaults = true

[commands.open_journal_stream]
keys = ["g a"]
"#,
    )
    .expect("valid keymap config");
    let mut keymap = Keymap::from_config(&keymap_config);
    let mut quick_open = QuickOpenState::new(20);
    let mut command_list = CommandListState::new();
    let mut workspace_switcher = WorkspaceSwitcherState::new();
    let mut rename_page_dialog = RenamePageDialogState::new();
    let mut delete_page_dialog = DeletePageDialogState::new();
    let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
    let mut should_render = false;

    let outcome = dispatch_key_action(
        KeyAction::OpenCommandList,
        &mut keymap,
        &mut executor,
        &mut runtime_state,
        &mut quick_open,
        &mut command_list,
        &mut workspace_switcher,
        &mut rename_page_dialog,
        &mut delete_page_dialog,
        &mut move_page_dialog,
        &[],
        Path::new("/tmp"),
        &config,
        None,
        40,
        &mut should_render,
    );
    assert!(matches!(outcome, CommandDispatchOutcome::Handled));
    assert!(command_list.is_open());

    let outcome = dispatch_command_list_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Char('g')),
        &mut keymap,
        &mut executor,
        &mut runtime_state,
        &mut quick_open,
        &mut command_list,
        &mut workspace_switcher,
        &mut rename_page_dialog,
        &mut delete_page_dialog,
        &mut move_page_dialog,
        &[],
        Path::new("/tmp"),
        &config,
        None,
        40,
        &mut should_render,
    );
    assert!(matches!(outcome, CommandDispatchOutcome::Handled));
    assert!(command_list.is_open(), "the owner consumed its filter key");
    assert!(!keymap.has_pending());
    assert!(keymap.get_pending_info(&executor.view_mode).is_none());
}

#[test]
fn test_dispatch_command_list_escape_clears_filter_before_closing_dialog() {
    let (mut executor, mut runtime_state, config) = test_runtime_state_and_executor();
    let mut keymap = Keymap::arrow_first();
    let mut quick_open = QuickOpenState::new(20);
    let mut command_list = CommandListState::new();
    let mut workspace_switcher = WorkspaceSwitcherState::new();
    let mut rename_page_dialog = RenamePageDialogState::new();
    let mut delete_page_dialog = DeletePageDialogState::new();
    let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
    let mut should_render = false;

    command_list.open(vec![
        crate::ui::command_list::CommandListEntry::section_header("Global".to_string()),
        crate::ui::command_list::CommandListEntry::binding_action(
            "Quick Open".to_string(),
            "Ctrl+P".to_string(),
            KeyAction::OpenQuickOpen,
        ),
    ]);
    command_list.insert_filter_char('q');

    let outcome = dispatch_command_list_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Escape),
        &mut keymap,
        &mut executor,
        &mut runtime_state,
        &mut quick_open,
        &mut command_list,
        &mut workspace_switcher,
        &mut rename_page_dialog,
        &mut delete_page_dialog,
        &mut move_page_dialog,
        &[],
        Path::new("/tmp"),
        &config,
        None,
        40,
        &mut should_render,
    );
    assert!(matches!(outcome, CommandDispatchOutcome::Handled));
    assert!(command_list.is_open());
    assert!(!command_list.has_active_filter());

    let outcome = dispatch_command_list_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Escape),
        &mut keymap,
        &mut executor,
        &mut runtime_state,
        &mut quick_open,
        &mut command_list,
        &mut workspace_switcher,
        &mut rename_page_dialog,
        &mut delete_page_dialog,
        &mut move_page_dialog,
        &[],
        Path::new("/tmp"),
        &config,
        None,
        40,
        &mut should_render,
    );
    assert!(matches!(outcome, CommandDispatchOutcome::Handled));
    assert!(!command_list.is_open());
}

#[test]
fn test_dispatch_command_list_typing_filters_without_activation_step() {
    let (mut executor, mut runtime_state, config) = test_runtime_state_and_executor();
    let mut keymap = Keymap::arrow_first();
    let mut quick_open = QuickOpenState::new(20);
    let mut command_list = CommandListState::new();
    let mut workspace_switcher = WorkspaceSwitcherState::new();
    let mut rename_page_dialog = RenamePageDialogState::new();
    let mut delete_page_dialog = DeletePageDialogState::new();
    let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
    let mut should_render = false;

    command_list.open(vec![
        crate::ui::command_list::CommandListEntry::section_header("Global".to_string()),
        crate::ui::command_list::CommandListEntry::binding_action(
            "Quick Open".to_string(),
            "Ctrl+P".to_string(),
            KeyAction::OpenQuickOpen,
        ),
        crate::ui::command_list::CommandListEntry::binding_action(
            "Workspace".to_string(),
            "Alt+O".to_string(),
            KeyAction::OpenWorkspaceSwitcher,
        ),
    ]);

    let outcome = dispatch_command_list_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Char('q')),
        &mut keymap,
        &mut executor,
        &mut runtime_state,
        &mut quick_open,
        &mut command_list,
        &mut workspace_switcher,
        &mut rename_page_dialog,
        &mut delete_page_dialog,
        &mut move_page_dialog,
        &[],
        Path::new("/tmp"),
        &config,
        None,
        40,
        &mut should_render,
    );

    assert!(matches!(outcome, CommandDispatchOutcome::Handled));
    assert_eq!(command_list.filter_query(), "q");
    assert_eq!(
        command_list.selected_action(),
        Some(KeyAction::OpenQuickOpen)
    );
}

#[test]
fn test_dispatch_command_list_slash_is_regular_filter_character() {
    let (mut executor, mut runtime_state, config) = test_runtime_state_and_executor();
    let mut keymap = Keymap::arrow_first();
    let mut quick_open = QuickOpenState::new(20);
    let mut command_list = CommandListState::new();
    let mut workspace_switcher = WorkspaceSwitcherState::new();
    let mut rename_page_dialog = RenamePageDialogState::new();
    let mut delete_page_dialog = DeletePageDialogState::new();
    let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
    let mut should_render = false;

    command_list.open(vec![
        crate::ui::command_list::CommandListEntry::section_header("Global".to_string()),
        crate::ui::command_list::CommandListEntry::binding_action(
            "Path / Slash".to_string(),
            "Ctrl+/".to_string(),
            KeyAction::OpenQuickOpen,
        ),
    ]);

    let outcome = dispatch_command_list_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Char('/')),
        &mut keymap,
        &mut executor,
        &mut runtime_state,
        &mut quick_open,
        &mut command_list,
        &mut workspace_switcher,
        &mut rename_page_dialog,
        &mut delete_page_dialog,
        &mut move_page_dialog,
        &[],
        Path::new("/tmp"),
        &config,
        None,
        40,
        &mut should_render,
    );

    assert!(matches!(outcome, CommandDispatchOutcome::Handled));
    assert_eq!(command_list.filter_query(), "/");
    assert_eq!(
        command_list.selected_action(),
        Some(KeyAction::OpenQuickOpen)
    );
}

#[test]
fn test_dispatch_command_list_plain_home_end_move_filter_cursor() {
    let (mut executor, mut runtime_state, config) = test_runtime_state_and_executor();
    let mut keymap = Keymap::arrow_first();
    let mut quick_open = QuickOpenState::new(20);
    let mut command_list = CommandListState::new();
    let mut workspace_switcher = WorkspaceSwitcherState::new();
    let mut rename_page_dialog = RenamePageDialogState::new();
    let mut delete_page_dialog = DeletePageDialogState::new();
    let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
    let mut should_render = false;

    command_list.open(vec![
        crate::ui::command_list::CommandListEntry::section_header("Global".to_string()),
        crate::ui::command_list::CommandListEntry::binding_action(
            "Quick Open".to_string(),
            "Ctrl+P".to_string(),
            KeyAction::OpenQuickOpen,
        ),
    ]);
    command_list.set_filter_query("quick".to_string());
    command_list.move_filter_left();
    command_list.move_filter_left();

    let outcome = dispatch_command_list_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::Home),
        &mut keymap,
        &mut executor,
        &mut runtime_state,
        &mut quick_open,
        &mut command_list,
        &mut workspace_switcher,
        &mut rename_page_dialog,
        &mut delete_page_dialog,
        &mut move_page_dialog,
        &[],
        Path::new("/tmp"),
        &config,
        None,
        40,
        &mut should_render,
    );

    assert!(matches!(outcome, CommandDispatchOutcome::Handled));
    assert_eq!(command_list.filter_cursor(), 0);
    assert_eq!(command_list.filter_query(), "quick");

    let outcome = dispatch_command_list_key_event(
        &NormalizedKey::bare(NormalizedKeyCode::End),
        &mut keymap,
        &mut executor,
        &mut runtime_state,
        &mut quick_open,
        &mut command_list,
        &mut workspace_switcher,
        &mut rename_page_dialog,
        &mut delete_page_dialog,
        &mut move_page_dialog,
        &[],
        Path::new("/tmp"),
        &config,
        None,
        40,
        &mut should_render,
    );

    assert!(matches!(outcome, CommandDispatchOutcome::Handled));
    assert_eq!(command_list.filter_cursor(), "quick".chars().count());
    assert_eq!(command_list.filter_query(), "quick");
}

#[test]
fn test_dispatch_command_list_ctrl_home_end_jump_list_edges() {
    let (mut executor, mut runtime_state, config) = test_runtime_state_and_executor();
    let mut keymap = Keymap::arrow_first();
    let mut quick_open = QuickOpenState::new(20);
    let mut command_list = CommandListState::new();
    let mut workspace_switcher = WorkspaceSwitcherState::new();
    let mut rename_page_dialog = RenamePageDialogState::new();
    let mut delete_page_dialog = DeletePageDialogState::new();
    let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
    let mut should_render = false;

    let entries = vec![
        crate::ui::command_list::CommandListEntry::section_header("Global".to_string()),
        crate::ui::command_list::CommandListEntry::binding_action(
            "One".to_string(),
            "1".to_string(),
            KeyAction::OpenQuickOpen,
        ),
        crate::ui::command_list::CommandListEntry::binding_action(
            "Two".to_string(),
            "2".to_string(),
            KeyAction::OpenWorkspaceSwitcher,
        ),
        crate::ui::command_list::CommandListEntry::section_header("Edit".to_string()),
        crate::ui::command_list::CommandListEntry::binding_action(
            "Three".to_string(),
            "3".to_string(),
            KeyAction::OpenCommandList,
        ),
    ];
    command_list.open(entries);
    command_list.set_viewport_height(2);
    command_list.set_filter_query("o".to_string());
    command_list.move_filter_home();
    command_list.scroll_by_lines(2);

    let outcome = dispatch_command_list_key_event(
        &NormalizedKey::new(NormalizedKeyCode::End, NormalizedModifiers::ctrl()),
        &mut keymap,
        &mut executor,
        &mut runtime_state,
        &mut quick_open,
        &mut command_list,
        &mut workspace_switcher,
        &mut rename_page_dialog,
        &mut delete_page_dialog,
        &mut move_page_dialog,
        &[],
        Path::new("/tmp"),
        &config,
        None,
        40,
        &mut should_render,
    );

    assert!(matches!(outcome, CommandDispatchOutcome::Handled));
    assert_eq!(command_list.scroll_offset(), 2);
    assert_eq!(command_list.filter_cursor(), 0);
    assert_eq!(command_list.filter_query(), "o");

    let outcome = dispatch_command_list_key_event(
        &NormalizedKey::new(NormalizedKeyCode::Home, NormalizedModifiers::ctrl()),
        &mut keymap,
        &mut executor,
        &mut runtime_state,
        &mut quick_open,
        &mut command_list,
        &mut workspace_switcher,
        &mut rename_page_dialog,
        &mut delete_page_dialog,
        &mut move_page_dialog,
        &[],
        Path::new("/tmp"),
        &config,
        None,
        40,
        &mut should_render,
    );

    assert!(matches!(outcome, CommandDispatchOutcome::Handled));
    assert_eq!(command_list.scroll_offset(), 0);
    assert_eq!(command_list.filter_cursor(), 0);
    assert_eq!(command_list.filter_query(), "o");
}

#[test]
fn test_dispatch_command_key_event_for_paste_forces_render_after_success() {
    set_test_backend(Box::new(TestClipboard {
        text: "pasted".to_string(),
    }));

    let (mut executor, mut runtime_state, config) = test_runtime_state_and_executor();
    let mut keymap = Keymap::arrow_first();
    let mut quick_open = QuickOpenState::new(20);
    let mut command_list = CommandListState::new();
    let mut workspace_switcher = WorkspaceSwitcherState::new();
    let mut rename_page_dialog = RenamePageDialogState::new();
    let mut delete_page_dialog = DeletePageDialogState::new();
    let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
    let mut should_render = false;

    let outcome = dispatch_command_key_event(
        &NormalizedKey::new(NormalizedKeyCode::Char('v'), NormalizedModifiers::ctrl()),
        &mut keymap,
        &mut executor,
        &mut runtime_state,
        &mut quick_open,
        &mut command_list,
        &mut workspace_switcher,
        &mut rename_page_dialog,
        &mut delete_page_dialog,
        &mut move_page_dialog,
        &[],
        Path::new("/tmp"),
        &config,
        None,
        40,
        &mut should_render,
    );

    assert!(matches!(outcome, CommandDispatchOutcome::Handled));
    assert!(should_render);
    let block_id = executor.active_block_id().unwrap();
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        "pasted"
    );

    clear_test_backend();
}

fn dispatch_terminal_paste_for_test(
    payload: &str,
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
    config: &AppConfig,
) -> (CommandDispatchOutcome, bool) {
    let mut keymap = Keymap::arrow_first();
    let mut quick_open = QuickOpenState::new(20);
    let mut command_list = CommandListState::new();
    let mut workspace_switcher = WorkspaceSwitcherState::new();
    let mut rename_page_dialog = RenamePageDialogState::new();
    let mut delete_page_dialog = DeletePageDialogState::new();
    let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
    let mut should_render = false;
    let outcome = dispatch_terminal_paste(
        payload.to_string(),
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
        40,
        &mut should_render,
    );
    (outcome, should_render)
}

#[test]
fn terminal_paste_edit_routes_to_clipboard_paste_with_one_undo_step() {
    set_test_backend(Box::new(TestClipboard {
        text: "clipboard text".to_string(),
    }));
    let (mut executor, mut runtime_state, config) = test_runtime_state_and_executor();
    let block_id = executor.active_block_id().unwrap();

    let (outcome, should_render) = dispatch_terminal_paste_for_test(
        "terminal payload",
        &mut executor,
        &mut runtime_state,
        &config,
    );

    assert!(matches!(outcome, CommandDispatchOutcome::Handled));
    assert!(should_render);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        "clipboard text"
    );
    assert_eq!(executor.undo_stack_len(), 1);
    clear_test_backend();
}

#[test]
fn terminal_paste_edit_inserts_blocks_from_payload_when_clipboard_is_empty() {
    set_test_backend(Box::new(TestClipboard {
        text: String::new(),
    }));
    let (mut executor, mut runtime_state, config) = test_runtime_state_and_executor();

    let (outcome, should_render) = dispatch_terminal_paste_for_test(
        "- one\r\n- two",
        &mut executor,
        &mut runtime_state,
        &config,
    );

    assert!(matches!(outcome, CommandDispatchOutcome::Handled));
    assert!(should_render);
    let page = executor
        .document
        .get_page(&PageKey::from_name("default"))
        .unwrap();
    let texts: Vec<String> = page
        .root_blocks
        .iter()
        .map(|id| {
            executor
                .document
                .get_block(id)
                .unwrap()
                .text_content()
                .to_string()
        })
        .collect();
    assert_eq!(texts, ["one", "two"]);
    assert_eq!(executor.undo_stack_len(), 1);
    clear_test_backend();
}

#[test]
fn terminal_paste_select_routes_to_block_paste_with_one_undo_step() {
    set_test_backend(Box::new(TestClipboard {
        text: "- pasted block".to_string(),
    }));
    let (mut executor, mut runtime_state, config) = test_runtime_state_and_executor();
    let selected = executor.active_block_id().unwrap();
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(selected),
        multi_block_selection: None,
        table_row_selection: None,
    });

    let (outcome, should_render) = dispatch_terminal_paste_for_test(
        "terminal payload",
        &mut executor,
        &mut runtime_state,
        &config,
    );

    assert!(matches!(outcome, CommandDispatchOutcome::Handled));
    assert!(should_render);
    let page = executor
        .document
        .get_page(&PageKey::from_name("default"))
        .unwrap();
    assert_eq!(page.root_blocks.len(), 1);
    assert_eq!(
        executor
            .document
            .get_block(&page.root_blocks[0])
            .unwrap()
            .text_content(),
        "pasted block"
    );
    assert_eq!(executor.undo_stack_len(), 1);
    clear_test_backend();
}

#[test]
fn terminal_paste_is_blocked_while_code_copy_chooser_owns_input() {
    let (mut executor, mut runtime_state, config) = test_runtime_state_and_executor();
    let block_id = executor.active_block_id().unwrap();
    let source = "`first` and `second`";
    executor.document.get_block_mut(&block_id).unwrap().text =
        crate::core::text::TextBuffer::from_str(source);
    runtime_state.code_copy_chooser =
        crate::ui::code_copy_chooser::CodeCopyChooserState::new(block_id, source);
    let text_before = executor
        .document
        .get_block(&block_id)
        .unwrap()
        .text_content();
    let mode_before = executor.editor_mode().clone();
    let undo_before = executor.undo_stack_len();

    let (outcome, should_render) = dispatch_terminal_paste_for_test(
        "must not be inserted",
        &mut executor,
        &mut runtime_state,
        &config,
    );

    assert!(matches!(outcome, CommandDispatchOutcome::Handled));
    assert!(!should_render);
    assert_eq!(
        executor
            .document
            .get_block(&block_id)
            .unwrap()
            .text_content(),
        text_before
    );
    assert_eq!(executor.editor_mode(), mode_before);
    assert_eq!(executor.undo_stack_len(), undo_before);
}

#[test]
fn terminal_paste_visual_mode_is_discarded() {
    let (mut executor, mut runtime_state, config) = test_runtime_state_and_executor();
    let block_id = executor.active_block_id().unwrap();
    executor.set_editor_mode(crate::core::commands::EditorMode::Visual {
        anchor: crate::core::cursor::Cursor::new(block_id, 0),
        head: crate::core::cursor::Cursor::new(block_id, 0),
    });

    let (outcome, should_render) = dispatch_terminal_paste_for_test(
        "terminal payload",
        &mut executor,
        &mut runtime_state,
        &config,
    );

    assert!(matches!(outcome, CommandDispatchOutcome::Handled));
    assert!(!should_render);
    assert!(runtime_state.flash_message.is_none());
    assert_eq!(executor.undo_stack_len(), 0);
}

#[test]
fn terminal_paste_rejection_uses_the_existing_availability_flash() {
    let (mut executor, mut runtime_state, config) = test_runtime_state_and_executor();
    executor.set_editor_mode(EditorMode::Select {
        selected_block: None,
        multi_block_selection: None,
        table_row_selection: None,
    });

    let (outcome, should_render) = dispatch_terminal_paste_for_test(
        "terminal payload",
        &mut executor,
        &mut runtime_state,
        &config,
    );

    assert!(matches!(outcome, CommandDispatchOutcome::Handled));
    assert!(should_render);
    assert_eq!(
        runtime_state.flash_message,
        Some("Paste Blocks is not available in the current context".to_string())
    );
    assert_eq!(executor.undo_stack_len(), 0);
}

#[test]
fn terminal_paste_clears_payload_after_routed_discarded_and_rejected_events() {
    set_test_backend(Box::new(TestClipboard {
        text: "clipboard text".to_string(),
    }));
    let (mut routed_executor, mut routed_runtime_state, config) = test_runtime_state_and_executor();
    let routed_block = routed_executor.active_block_id().unwrap();
    let _ = dispatch_terminal_paste_for_test(
        "routed payload",
        &mut routed_executor,
        &mut routed_runtime_state,
        &config,
    );
    set_test_backend(Box::new(TestClipboard::default()));
    assert!(routed_executor.execute(Command::PasteFromClipboard).success);
    assert_eq!(
        routed_executor
            .document
            .get_block(&routed_block)
            .unwrap()
            .text_content(),
        "clipboard text"
    );

    let (mut discarded_executor, mut discarded_runtime_state, _) =
        test_runtime_state_and_executor();
    let discarded_block = discarded_executor.active_block_id().unwrap();
    discarded_executor.set_pending_terminal_paste_payload(Some("previous payload".to_string()));
    discarded_executor.set_editor_mode(crate::core::commands::EditorMode::Visual {
        anchor: crate::core::cursor::Cursor::new(discarded_block, 0),
        head: crate::core::cursor::Cursor::new(discarded_block, 0),
    });
    let _ = dispatch_terminal_paste_for_test(
        "discarded payload",
        &mut discarded_executor,
        &mut discarded_runtime_state,
        &config,
    );
    discarded_executor.set_editor_mode(crate::core::commands::EditorMode::Edit {
        cursor: crate::core::cursor::Cursor::new(discarded_block, 0),
        char_selection: None,
    });
    assert!(
        discarded_executor
            .execute(Command::PasteFromClipboard)
            .success
    );
    assert_eq!(
        discarded_executor
            .document
            .get_block(&discarded_block)
            .unwrap()
            .text_content(),
        ""
    );

    let (mut rejected_executor, mut rejected_runtime_state, _) = test_runtime_state_and_executor();
    let rejected_block = rejected_executor.active_block_id().unwrap();
    rejected_executor.set_editor_mode(EditorMode::Select {
        selected_block: None,
        multi_block_selection: None,
        table_row_selection: None,
    });
    let _ = dispatch_terminal_paste_for_test(
        "rejected payload",
        &mut rejected_executor,
        &mut rejected_runtime_state,
        &config,
    );
    rejected_executor.set_editor_mode(crate::core::commands::EditorMode::Edit {
        cursor: crate::core::cursor::Cursor::new(rejected_block, 0),
        char_selection: None,
    });
    assert!(
        rejected_executor
            .execute(Command::PasteFromClipboard)
            .success
    );
    assert_eq!(
        rejected_executor
            .document
            .get_block(&rejected_block)
            .unwrap()
            .text_content(),
        ""
    );
    clear_test_backend();
}

#[test]
fn terminal_paste_discards_each_non_ordinary_input_owner() {
    fn assert_discarded(
        configure: impl FnOnce(
            &mut CommandExecutor,
            &mut AppRuntimeState,
            &mut QuickOpenState,
            &mut CommandListState,
            &mut WorkspaceSwitcherState,
            &mut RenamePageDialogState,
            &mut DeletePageDialogState,
            &mut MovePageToWorkspaceDialogState,
            &AppConfig,
        ),
    ) {
        let (mut executor, mut runtime_state, config) = test_runtime_state_and_executor();
        let block_id = executor.active_block_id().unwrap();
        let mut keymap = Keymap::arrow_first();
        let mut quick_open = QuickOpenState::new(20);
        let mut command_list = CommandListState::new();
        let mut workspace_switcher = WorkspaceSwitcherState::new();
        let mut rename_page_dialog = RenamePageDialogState::new();
        let mut delete_page_dialog = DeletePageDialogState::new();
        let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
        let mut should_render = false;
        configure(
            &mut executor,
            &mut runtime_state,
            &mut quick_open,
            &mut command_list,
            &mut workspace_switcher,
            &mut rename_page_dialog,
            &mut delete_page_dialog,
            &mut move_page_dialog,
            &config,
        );

        let outcome = dispatch_terminal_paste(
            "terminal payload".to_string(),
            &mut keymap,
            &mut executor,
            &mut runtime_state,
            &mut quick_open,
            &mut command_list,
            &mut workspace_switcher,
            &mut rename_page_dialog,
            &mut delete_page_dialog,
            &mut move_page_dialog,
            &[],
            Path::new("/tmp"),
            &config,
            None,
            40,
            &mut should_render,
        );

        assert!(matches!(outcome, CommandDispatchOutcome::Handled));
        assert!(!should_render);
        assert_eq!(
            executor
                .document
                .get_block(&block_id)
                .unwrap()
                .text_content(),
            ""
        );
        assert_eq!(executor.undo_stack_len(), 0);
        assert!(runtime_state.flash_message.is_none());
    }

    assert_discarded(|executor, _, _, _, _, dialog, _, _, _| {
        dialog.open(
            PageKey::from_name("default"),
            "default".to_string(),
            &executor.document,
        );
    });
    assert_discarded(|_, _, _, _, _, _, dialog, _, _| dialog.open("default".to_string(), false));
    assert_discarded(|_, _, _, _, _, _, _, dialog, _| {
        dialog.open(
            "default".to_string(),
            Path::new("/tmp").to_path_buf(),
            "pages",
            &[],
        );
    });
    assert_discarded(|_, _, _, _, switcher, _, _, _, _| switcher.open(Vec::new()));
    assert_discarded(|_, _, _, list, _, _, _, _, _| list.open(Vec::new()));
    assert_discarded(|executor, runtime, _, _, _, _, _, _, config| {
        runtime.table_editor = Some(crate::ui::table_editor::TableEditorState::open(
            crate::core::commands::table_editor::TableEditorData {
                block_id: executor.active_block_id().unwrap(),
                table_segment_byte_range: 0..0,
                original_block_text: String::new(),
                headers: vec!["Header".to_string()],
                alignments: vec![crate::core::commands::table_editor::TableAlignment::Left],
                rows: vec![vec!["Value".to_string()]],
                available_width: 20,
            },
            config.visual.table.clone(),
        ));
    });
    assert_discarded(|executor, _, quick_open, _, _, _, _, _, _| {
        quick_open.open(&executor.document)
    });
    assert_discarded(|executor, runtime, _, _, _, _, _, _, _| {
        assert!(runtime.page_search.open(executor));
    });
    assert_discarded(|executor, _, _, _, _, _, _, _, _| {
        let block_id = executor.active_block_id().unwrap();
        executor.page_link_autocomplete = Some(crate::core::commands::PageLinkAutocompleteState {
            block_id,
            start_offset: 0,
            query: String::new(),
        });
    });
    assert_discarded(|executor, _, _, _, _, _, _, _, _| {
        let block_id = executor.active_block_id().unwrap();
        executor.tag_autocomplete = Some(crate::core::commands::TagAutocompleteState {
            block_id,
            start_offset: 0,
            query: String::new(),
        });
    });
    assert_discarded(|executor, _, _, _, _, _, _, _, _| {
        let block_id = executor.active_block_id().unwrap();
        executor.property_autocomplete = Some(crate::core::commands::PropertyAutocompleteState {
            block_id,
            kind: crate::core::commands::PropertyAutocompleteKind::Key,
            replace_start: 0,
            replace_end: 0,
            query: String::new(),
            property_key: None,
            prefix: false,
        });
    });
}

#[test]
fn ctrl_k_o_opens_reference_before_normal_active_pane_navigation() {
    let (mut executor, mut runtime_state, config) = test_runtime_state_and_executor();
    let mut keymap = Keymap::arrow_first();
    let mut quick_open = QuickOpenState::new(20);
    let mut command_list = CommandListState::new();
    let mut workspace_switcher = WorkspaceSwitcherState::new();
    let mut rename_page_dialog = RenamePageDialogState::new();
    let mut delete_page_dialog = DeletePageDialogState::new();
    let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
    let mut should_render = false;
    let original_target = executor.current_view_target();

    for key in [
        NormalizedKey::new(NormalizedKeyCode::Char('k'), NormalizedModifiers::ctrl()),
        NormalizedKey::bare(NormalizedKeyCode::Char('o')),
    ] {
        let outcome = dispatch_command_key_event(
            &key,
            &mut keymap,
            &mut executor,
            &mut runtime_state,
            &mut quick_open,
            &mut command_list,
            &mut workspace_switcher,
            &mut rename_page_dialog,
            &mut delete_page_dialog,
            &mut move_page_dialog,
            &[],
            Path::new("/tmp"),
            &config,
            None,
            40,
            &mut should_render,
        );
        assert!(matches!(outcome, CommandDispatchOutcome::Handled));
    }

    assert!(should_render);
    assert_eq!(executor.current_view_target(), original_target);
    assert_eq!(
        executor
            .pane_state
            .reference()
            .expect("reference pane")
            .target,
        original_target
    );

    assert!(
        executor
            .execute(Command::OpenPageByName {
                query: "After Ctrl+K o".to_string(),
            })
            .success
    );
    assert_ne!(executor.current_view_target(), original_target);
    assert_eq!(
        executor
            .pane_state
            .reference()
            .expect("reference pane")
            .target,
        original_target
    );
}

#[test]
fn cut_block_selection_refreshes_inactive_viewport_and_page_search() {
    set_test_backend(Box::new(TestClipboard::default()));

    let (mut executor, mut runtime_state, config) = test_runtime_state_and_executor();
    let shared_block = executor
        .editor_mode()
        .cursor()
        .expect("default page starts editable")
        .block_id;
    executor
        .document
        .get_block_mut(&shared_block)
        .expect("default block exists")
        .insert_text(0, "needle");
    assert!(
        executor
            .execute(Command::OpenCurrentTargetInReferencePane)
            .success
    );
    let mut reference = executor
        .pane_state
        .reference()
        .expect("reference pane")
        .clone();
    reference.state.scroll_top = 29;
    assert!(executor.pane_state.set_pane(PaneId::Reference, reference));

    runtime_state
        .reference_pane_render
        .viewport
        .set_focus(shared_block);
    runtime_state
        .reference_pane_render
        .viewport
        .cache_neighborhood(&PageKey::from_name("default"), vec![shared_block]);
    assert!(
        runtime_state
            .reference_pane_render
            .viewport
            .get_cached_neighborhood(&PageKey::from_name("default"))
            .is_some()
    );
    assert!(
        runtime_state
            .reference_pane_render
            .page_search
            .open(&mut executor)
    );
    assert!(
        runtime_state
            .reference_pane_render
            .page_search
            .insert_char('n', &mut executor)
    );
    assert_eq!(
        runtime_state
            .reference_pane_render
            .page_search
            .match_count(),
        1
    );

    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(shared_block),
        multi_block_selection: None,
        table_row_selection: None,
    });
    let mut quick_open = QuickOpenState::new(20);
    let mut rename_page_dialog = RenamePageDialogState::new();
    let mut delete_page_dialog = DeletePageDialogState::new();
    let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
    let mut should_render = false;

    assert!(matches!(
        dispatch_command_action(
            Command::CutBlockSelection,
            &mut executor,
            &mut runtime_state,
            &mut quick_open,
            &mut rename_page_dialog,
            &mut delete_page_dialog,
            &mut move_page_dialog,
            Path::new("/tmp"),
            &config,
            None,
            40,
            &mut should_render,
        ),
        CommandDispatchOutcome::Handled
    ));

    assert!(should_render);
    assert!(executor.document.get_block(&shared_block).is_none());
    assert!(
        !runtime_state
            .reference_pane_render
            .viewport
            .has_cached_neighborhood(),
        "the inactive pane viewport cache must refresh after cut"
    );
    assert_eq!(
        runtime_state
            .reference_pane_render
            .page_search
            .match_count(),
        0
    );
    assert_eq!(
        executor
            .pane_state
            .reference()
            .expect("reference pane")
            .state
            .scroll_top,
        29
    );

    clear_test_backend();
}

#[test]
fn cut_selection_refreshes_both_pane_viewports_and_page_searches() {
    set_test_backend(Box::new(TestClipboard::default()));

    let (mut executor, mut runtime_state, config) = test_runtime_state_and_executor();
    let shared_block = executor
        .editor_mode()
        .cursor()
        .expect("default page starts editable")
        .block_id;
    executor
        .document
        .get_block_mut(&shared_block)
        .expect("default block exists")
        .insert_text(0, "needle tail");
    assert!(
        executor
            .execute(Command::OpenCurrentTargetInReferencePane)
            .success
    );
    let mut primary = executor.pane_state.primary().clone();
    primary.state.scroll_top = 17;
    assert!(executor.pane_state.set_pane(PaneId::Primary, primary));
    let mut reference = executor
        .pane_state
        .reference()
        .expect("reference pane")
        .clone();
    reference.state.scroll_top = 29;
    assert!(executor.pane_state.set_pane(PaneId::Reference, reference));

    runtime_state.viewport.set_scroll_offset(17);
    runtime_state.viewport.set_focus(shared_block);
    runtime_state
        .viewport
        .cache_neighborhood(&PageKey::from_name("default"), vec![shared_block]);
    runtime_state
        .reference_pane_render
        .viewport
        .set_focus(shared_block);
    runtime_state
        .reference_pane_render
        .viewport
        .cache_neighborhood(&PageKey::from_name("default"), vec![shared_block]);
    assert!(
        runtime_state
            .viewport
            .get_cached_neighborhood(&PageKey::from_name("default"))
            .is_some()
    );
    assert!(
        runtime_state
            .reference_pane_render
            .viewport
            .get_cached_neighborhood(&PageKey::from_name("default"))
            .is_some()
    );

    assert!(runtime_state.page_search.open(&mut executor));
    assert!(runtime_state.page_search.insert_char('n', &mut executor));
    assert_eq!(runtime_state.page_search.match_count(), 1);
    assert!(
        runtime_state
            .reference_pane_render
            .page_search
            .open(&mut executor)
    );
    assert!(
        runtime_state
            .reference_pane_render
            .page_search
            .insert_char('n', &mut executor)
    );
    assert_eq!(
        runtime_state
            .reference_pane_render
            .page_search
            .match_count(),
        1
    );

    executor.set_editor_mode(crate::core::commands::EditorMode::Edit {
        cursor: crate::core::cursor::Cursor::new(shared_block, "needle".len()),
        char_selection: Some(crate::core::commands::types::CharSelection { anchor_offset: 0 }),
    });
    let mut quick_open = QuickOpenState::new(20);
    let mut rename_page_dialog = RenamePageDialogState::new();
    let mut delete_page_dialog = DeletePageDialogState::new();
    let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
    let mut should_render = false;

    assert!(matches!(
        dispatch_command_action(
            Command::CutSelection,
            &mut executor,
            &mut runtime_state,
            &mut quick_open,
            &mut rename_page_dialog,
            &mut delete_page_dialog,
            &mut move_page_dialog,
            Path::new("/tmp"),
            &config,
            None,
            40,
            &mut should_render,
        ),
        CommandDispatchOutcome::Handled
    ));

    assert!(should_render);
    assert_eq!(
        executor
            .document
            .get_block(&shared_block)
            .expect("shared block remains after character cut")
            .text_content(),
        " tail"
    );
    assert!(
        !runtime_state.viewport.has_cached_neighborhood(),
        "the active pane viewport cache must refresh after cut"
    );
    assert!(
        !runtime_state
            .reference_pane_render
            .viewport
            .has_cached_neighborhood(),
        "the inactive pane viewport cache must refresh after cut"
    );
    assert_eq!(runtime_state.page_search.match_count(), 0);
    assert_eq!(
        runtime_state
            .reference_pane_render
            .page_search
            .match_count(),
        0
    );
    assert_eq!(
        executor.pane_state.primary().state.scroll_top,
        17,
        "the active pane keeps its independent scroll position"
    );
    assert_eq!(
        executor
            .pane_state
            .reference()
            .expect("reference pane")
            .state
            .scroll_top,
        29,
        "the inactive pane keeps its independent scroll position"
    );

    clear_test_backend();
}

#[test]
fn shared_document_mutation_dispatch_refreshes_both_panes_for_collapse_and_creation_routes() {
    macro_rules! dispatch {
        ($command:expr, $executor:expr, $runtime_state:expr, $config:expr) => {{
            let mut quick_open = QuickOpenState::new(20);
            let mut rename_page_dialog = RenamePageDialogState::new();
            let mut delete_page_dialog = DeletePageDialogState::new();
            let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
            let mut should_render = false;
            assert!(matches!(
                dispatch_command_action(
                    $command,
                    $executor,
                    $runtime_state,
                    &mut quick_open,
                    &mut rename_page_dialog,
                    &mut delete_page_dialog,
                    &mut move_page_dialog,
                    Path::new("/tmp"),
                    $config,
                    None,
                    40,
                    &mut should_render,
                ),
                CommandDispatchOutcome::Handled
            ));
            assert!(should_render);
        }};
    }

    // Collapse and expand both persist the block state and must refresh the
    // inactive view even though its scroll and local search query are independent.
    let (mut executor, mut runtime_state, config) = test_runtime_state_and_executor();
    let parent = prime_dual_pane_document_mutation_runtime(&mut executor, &mut runtime_state);
    let child = executor.document.create_block();
    assert!(executor.document.set_parent(&child, Some(parent)));
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(parent),
        multi_block_selection: None,
        table_row_selection: None,
    });
    let mut primary = executor.pane_state.primary().clone();
    primary.state.scroll_top = 17;
    assert!(executor.pane_state.set_pane(PaneId::Primary, primary));
    dispatch!(
        Command::CollapseBlock,
        &mut executor,
        &mut runtime_state,
        &config
    );
    assert!(executor.document.get_block(&parent).unwrap().collapsed);
    assert_dual_pane_document_mutation_refresh(&executor, &runtime_state, 1, 1, Some(17));

    let history_before_noop = executor.navigation_history.clone();
    runtime_state
        .viewport
        .cache_neighborhood(&PageKey::from_name("default"), vec![parent]);
    runtime_state
        .reference_pane_render
        .viewport
        .cache_neighborhood(&PageKey::from_name("default"), vec![parent]);
    dispatch!(
        Command::CollapseBlock,
        &mut executor,
        &mut runtime_state,
        &config
    );
    assert!(executor.document.get_block(&parent).unwrap().collapsed);
    // A no-op is not a document mutation: nothing is refreshed.
    assert!(runtime_state.viewport.has_cached_neighborhood());
    assert_eq!(executor.navigation_history, history_before_noop);

    runtime_state
        .viewport
        .cache_neighborhood(&PageKey::from_name("default"), vec![parent]);
    runtime_state
        .reference_pane_render
        .viewport
        .cache_neighborhood(&PageKey::from_name("default"), vec![parent]);
    dispatch!(
        Command::ExpandBlock,
        &mut executor,
        &mut runtime_state,
        &config
    );
    assert!(!executor.document.get_block(&parent).unwrap().collapsed);
    assert_dual_pane_document_mutation_refresh(&executor, &runtime_state, 1, 1, Some(17));

    // Property navigation can create a property block.
    let (mut executor, mut runtime_state, config) = test_runtime_state_and_executor();
    prime_dual_pane_document_mutation_runtime(&mut executor, &mut runtime_state);
    dispatch!(
        Command::GoToPageProperty,
        &mut executor,
        &mut runtime_state,
        &config
    );
    assert_eq!(
        executor
            .document
            .get_property_blocks(&PageKey::from_name("default"))
            .len(),
        1
    );
    assert_dual_pane_document_mutation_refresh(&executor, &runtime_state, 1, 1, Some(17));

    // Normal and Journal page-opening routes can materialize pages/root blocks.
    let (mut executor, mut runtime_state, config) = test_runtime_state_and_executor();
    prime_dual_pane_document_mutation_runtime(&mut executor, &mut runtime_state);
    dispatch!(
        Command::OpenPageByName {
            query: "Created Page".to_string(),
        },
        &mut executor,
        &mut runtime_state,
        &config
    );
    assert!(
        executor
            .document
            .get_page(&PageKey::from_name("Created Page"))
            .is_some()
    );
    assert_dual_pane_document_mutation_refresh(&executor, &runtime_state, 0, 1, None);

    let (mut executor, mut runtime_state, config) = test_runtime_state_and_executor();
    prime_dual_pane_document_mutation_runtime(&mut executor, &mut runtime_state);
    let date = chrono::NaiveDate::from_ymd_opt(2025, 12, 31).unwrap();
    dispatch!(
        Command::OpenJournalAtDate { date },
        &mut executor,
        &mut runtime_state,
        &config
    );
    assert!(
        executor
            .document
            .get_page(&PageKey::from_name(
                &crate::core::journal::format_journal_filename(date),
            ))
            .is_some()
    );
    assert_dual_pane_document_mutation_refresh(&executor, &runtime_state, 0, 1, None);

    // Active-pane link navigation can materialize a missing target page/root block.
    // Exercise every execution-capable path rather than creating the target directly.
    for command in [
        Command::FollowLink,
        Command::OpenFirstLink,
        Command::OpenLinkAtIndex { index: 0 },
    ] {
        let (mut executor, mut runtime_state, config) = test_runtime_state_and_executor();
        let source_block =
            prime_dual_pane_document_mutation_runtime(&mut executor, &mut runtime_state);
        assert!(
            executor
                .execute(Command::InsertText {
                    text: "[[Materialized Link]]".to_string(),
                })
                .success
        );
        match command {
            Command::FollowLink => {
                executor.set_editor_mode(crate::core::commands::EditorMode::Edit {
                    cursor: crate::core::cursor::Cursor::new(source_block, 3),
                    char_selection: None,
                })
            }
            Command::OpenFirstLink | Command::OpenLinkAtIndex { .. } => {
                executor.set_editor_mode(EditorMode::Select {
                    selected_block: Some(source_block),
                    multi_block_selection: None,
                    table_row_selection: None,
                });
            }
            _ => unreachable!("only link-opening commands are exercised"),
        }
        dispatch!(command.clone(), &mut executor, &mut runtime_state, &config);
        assert!(
            executor
                .document
                .get_page(&PageKey::from_name("Materialized Link"))
                .is_some()
        );
        assert_eq!(
            executor.current_view_target(),
            crate::core::view_state::ViewTarget::SinglePage(PageKey::from_name(
                "Materialized Link"
            )),
            "{command:?} must follow the materialized page link"
        );
        // The source edit deliberately happens before dispatch without touching
        // either search cache. Link opening rebuilds both pane-local searches;
        // each now sees the two current `n` matches in the shared page state.
        assert_dual_pane_document_mutation_refresh(&executor, &runtime_state, 2, 2, None);
    }

    // Content-search navigation expands a real collapsed ancestor on the shared
    // page. Both pane render caches/searches refresh, while their scroll offsets
    // remain pane-local.
    let (mut executor, mut runtime_state, config) = test_runtime_state_and_executor();
    let parent = prime_dual_pane_document_mutation_runtime(&mut executor, &mut runtime_state);
    let child = executor.document.create_block();
    assert!(executor.document.set_parent(&child, Some(parent)));
    executor.set_editor_mode(EditorMode::Select {
        selected_block: Some(parent),
        multi_block_selection: None,
        table_row_selection: None,
    });
    assert!(executor.execute(Command::CollapseBlock).success);
    assert!(executor.document.get_block(&parent).unwrap().collapsed);
    runtime_state
        .viewport
        .cache_neighborhood(&PageKey::from_name("default"), vec![parent, child]);
    runtime_state
        .reference_pane_render
        .viewport
        .cache_neighborhood(&PageKey::from_name("default"), vec![parent, child]);
    dispatch!(
        Command::OpenPageAndJumpToBlock {
            page_key: PageKey::from_name("default"),
            block_id: child,
        },
        &mut executor,
        &mut runtime_state,
        &config
    );
    assert!(!executor.document.get_block(&parent).unwrap().collapsed);
    assert_dual_pane_document_mutation_refresh(&executor, &runtime_state, 1, 1, Some(17));
}

#[test]
fn follow_link_in_reference_materialization_refreshes_both_pane_runtime_caches() {
    let (mut executor, mut runtime_state, config) = test_runtime_state_and_executor();
    let source_block = prime_dual_pane_document_mutation_runtime(&mut executor, &mut runtime_state);
    let missing_page_name = "Materialized Reference Link";

    // Change the shared source after both pane-local searches have cached their
    // original one-match result. The command under test—not setup—must reconcile
    // those stale caches while materializing the linked target.
    executor
        .document
        .get_block_mut(&source_block)
        .expect("shared source block")
        .insert_text(0, &format!("[[{missing_page_name}]] "));
    executor.set_editor_mode(crate::core::commands::EditorMode::Edit {
        cursor: crate::core::cursor::Cursor::new(source_block, 3),
        char_selection: None,
    });

    let mut quick_open = QuickOpenState::new(20);
    let mut rename_page_dialog = RenamePageDialogState::new();
    let mut delete_page_dialog = DeletePageDialogState::new();
    let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
    let mut should_render = false;
    assert!(matches!(
        dispatch_command_action(
            Command::FollowLinkInReferencePane,
            &mut executor,
            &mut runtime_state,
            &mut quick_open,
            &mut rename_page_dialog,
            &mut delete_page_dialog,
            &mut move_page_dialog,
            Path::new("/tmp"),
            &config,
            None,
            40,
            &mut should_render,
        ),
        CommandDispatchOutcome::Handled
    ));

    assert!(should_render);
    let missing_page_key = PageKey::from_name(missing_page_name);
    let materialized_page = executor
        .document
        .get_page(&missing_page_key)
        .expect("reference link must materialize the missing shared page");
    assert_eq!(materialized_page.root_blocks.len(), 1);
    assert_eq!(
        executor
            .pane_state
            .reference()
            .expect("reference pane")
            .target,
        crate::core::view_state::ViewTarget::SinglePage(missing_page_key)
    );
    assert!(!runtime_state.viewport.has_cached_neighborhood());
    assert!(
        !runtime_state
            .reference_pane_render
            .viewport
            .has_cached_neighborhood()
    );
    assert_eq!(
        runtime_state.page_search.match_count(),
        3,
        "the active pane search must be refreshed from the changed shared source"
    );
    assert_eq!(
        runtime_state
            .reference_pane_render
            .page_search
            .match_count(),
        3,
        "the reference search includes the reindexed source backlink"
    );
    assert_eq!(
        executor.pane_state.primary().state.scroll_top,
        17,
        "reference navigation must retain the independent active-pane scroll"
    );
    assert_eq!(
        executor
            .pane_state
            .reference()
            .expect("reference pane")
            .state
            .scroll_top,
        0,
        "the replacement reference target starts at its valid independent scroll origin"
    );
}

#[test]
fn test_dispatch_command_key_event_opens_move_page_dialog_for_normal_page() {
    let (mut executor, mut runtime_state, config) = test_runtime_state_and_executor();
    let mut keymap = Keymap::arrow_first();
    let mut quick_open = QuickOpenState::new(20);
    let mut command_list = CommandListState::new();
    let mut workspace_switcher = WorkspaceSwitcherState::new();
    let mut rename_page_dialog = RenamePageDialogState::new();
    let mut delete_page_dialog = DeletePageDialogState::new();
    let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
    let mut should_render = false;

    let outcome = dispatch_key_action(
        KeyAction::Command(Command::OpenMovePageToWorkspaceDialog),
        &mut keymap,
        &mut executor,
        &mut runtime_state,
        &mut quick_open,
        &mut command_list,
        &mut workspace_switcher,
        &mut rename_page_dialog,
        &mut delete_page_dialog,
        &mut move_page_dialog,
        &[],
        Path::new("/tmp/workspaces/Privat"),
        &config,
        None,
        40,
        &mut should_render,
    );

    assert!(matches!(outcome, CommandDispatchOutcome::Handled));
    assert!(move_page_dialog.is_open());
    assert_eq!(move_page_dialog.page_display_name, "default");
    assert!(should_render);
}

#[test]
fn pck18d_move_dialog_actions_remain_available_only_while_open() {
    let (mut executor, mut runtime_state, config) = test_runtime_state_and_executor();
    let mut keymap = Keymap::arrow_first();
    let mut quick_open = QuickOpenState::new(20);
    let mut command_list = CommandListState::new();
    let mut workspace_switcher = WorkspaceSwitcherState::new();
    let mut rename_page_dialog = RenamePageDialogState::new();
    let mut delete_page_dialog = DeletePageDialogState::new();
    let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
    let mut should_render = false;

    let root_key = crate::core::document::PageKey::from_name("default");
    let root_block = executor
        .document
        .create_block_with_text("[[Alpha]] [[Beta]]");
    executor
        .document
        .add_root_block_to_page(&root_key, root_block);
    executor.document.get_or_create_page("Alpha".to_string());
    executor.document.get_or_create_page("Beta".to_string());
    executor
        .link_index()
        .borrow_mut()
        .rebuild_from_document(&executor.document);

    let _ = dispatch_key_action(
        KeyAction::Command(Command::MovePageToWorkspaceSelectAllLinkedPages),
        &mut keymap,
        &mut executor,
        &mut runtime_state,
        &mut quick_open,
        &mut command_list,
        &mut workspace_switcher,
        &mut rename_page_dialog,
        &mut delete_page_dialog,
        &mut move_page_dialog,
        &[],
        Path::new("/tmp/workspaces/Privat"),
        &config,
        None,
        40,
        &mut should_render,
    );
    assert!(move_page_dialog.selected_linked_page_keys().is_empty());

    let _ = dispatch_key_action(
        KeyAction::Command(Command::OpenMovePageToWorkspaceDialog),
        &mut keymap,
        &mut executor,
        &mut runtime_state,
        &mut quick_open,
        &mut command_list,
        &mut workspace_switcher,
        &mut rename_page_dialog,
        &mut delete_page_dialog,
        &mut move_page_dialog,
        &[],
        Path::new("/tmp/workspaces/Privat"),
        &config,
        None,
        40,
        &mut should_render,
    );

    should_render = false;
    let _ = dispatch_key_action(
        KeyAction::Command(Command::MovePageToWorkspaceDeselectAllLinkedPages),
        &mut keymap,
        &mut executor,
        &mut runtime_state,
        &mut quick_open,
        &mut command_list,
        &mut workspace_switcher,
        &mut rename_page_dialog,
        &mut delete_page_dialog,
        &mut move_page_dialog,
        &[],
        Path::new("/tmp/workspaces/Privat"),
        &config,
        None,
        40,
        &mut should_render,
    );

    assert!(should_render);
    assert!(move_page_dialog.selected_linked_page_keys().is_empty());

    should_render = false;
    let _ = dispatch_key_action(
        KeyAction::Command(Command::MovePageToWorkspaceSelectAllLinkedPages),
        &mut keymap,
        &mut executor,
        &mut runtime_state,
        &mut quick_open,
        &mut command_list,
        &mut workspace_switcher,
        &mut rename_page_dialog,
        &mut delete_page_dialog,
        &mut move_page_dialog,
        &[],
        Path::new("/tmp/workspaces/Privat"),
        &config,
        None,
        40,
        &mut should_render,
    );

    assert!(should_render);
    assert_eq!(
        move_page_dialog.selected_linked_page_keys(),
        vec![
            crate::core::document::PageKey::from_name("Alpha"),
            crate::core::document::PageKey::from_name("Beta")
        ]
    );
}

#[test]
fn pck18c_dispatch_rejects_unavailable_command_with_english_flash() {
    let (mut executor, mut runtime_state, config) = test_runtime_state_and_executor();
    let (outcome, should_render, _, _) = dispatch_key_action_for_test(
        KeyAction::Command(Command::OpenTableEditor { available_width: 0 }),
        &mut executor,
        &mut runtime_state,
        &config,
    );

    assert!(matches!(outcome, CommandDispatchOutcome::Handled));
    assert!(should_render);
    assert_eq!(
        runtime_state.flash_message,
        Some("Open Table Editor is not available in the current context".to_string())
    );
}

#[test]
fn pck18c_dispatch_rejection_changes_no_state_and_raises_no_alert() {
    let (mut executor, mut runtime_state, config) = test_runtime_state_and_executor();
    let block = executor.active_block_id().expect("default active block");
    let text_before = executor
        .document
        .get_block(&block)
        .expect("default block")
        .text
        .to_string();
    let mode_before = executor.editor_mode();
    let target_before = executor.current_view_target();
    let history_before = executor.navigation_history.clone();
    let can_undo_before = executor.can_undo();

    let _ = dispatch_key_action_for_test(
        KeyAction::Command(Command::OpenTableEditor { available_width: 0 }),
        &mut executor,
        &mut runtime_state,
        &config,
    );

    assert_eq!(
        executor
            .document
            .get_block(&block)
            .expect("default block")
            .text
            .to_string(),
        text_before
    );
    assert_eq!(executor.editor_mode(), mode_before);
    assert_eq!(executor.current_view_target(), target_before);
    assert_eq!(executor.navigation_history, history_before);
    assert_eq!(executor.can_undo(), can_undo_before);
    assert!(executor.status_alert().is_none());
}

#[test]
fn pck18c_dispatch_executes_available_command_without_flash() {
    let (mut executor, mut runtime_state, config) = test_runtime_state_and_executor();
    let (_, _, quick_open, _) = dispatch_key_action_for_test(
        KeyAction::OpenQuickOpen,
        &mut executor,
        &mut runtime_state,
        &config,
    );

    assert!(quick_open.is_open());
    assert!(runtime_state.flash_message.is_none());
}

#[test]
fn pck18c_dispatch_does_not_gate_action_without_registry_entry() {
    let (mut executor, mut runtime_state, config) = test_runtime_state_and_executor();
    let block = executor.active_block_id().expect("default active block");
    let _ = dispatch_key_action_for_test(
        KeyAction::Command(Command::InsertText {
            text: "x".to_string(),
        }),
        &mut executor,
        &mut runtime_state,
        &config,
    );

    assert_eq!(
        executor
            .document
            .get_block(&block)
            .expect("default block")
            .text
            .to_string(),
        "x"
    );
    assert!(runtime_state.flash_message.is_none());
}

#[test]
fn pck18c_dispatch_keeps_noop_command_available_without_feedback() {
    let (mut executor, mut runtime_state, config) = test_runtime_state_and_executor();
    let mode_before = executor.editor_mode();
    let _ = dispatch_key_action_for_test(
        KeyAction::Command(Command::MoveLeft),
        &mut executor,
        &mut runtime_state,
        &config,
    );

    assert_eq!(executor.editor_mode(), mode_before);
    assert!(runtime_state.flash_message.is_none());
}

#[test]
fn pck18c_open_command_list_reuses_its_dispatch_capabilities() {
    let (mut executor, mut runtime_state, config) = test_runtime_state_and_executor();
    let (_, _, _, command_list) = dispatch_key_action_for_test(
        KeyAction::OpenCommandList,
        &mut executor,
        &mut runtime_state,
        &config,
    );

    assert!(command_list.is_open());
    assert!(runtime_state.flash_message.is_none());
}

#[test]
fn runtime_command_boundary_restores_actual_scroll_through_keyboard_history() {
    let (mut executor, mut runtime_state, config) = test_runtime_state_and_executor();
    runtime_state.viewport.set_scroll_offset(37);

    dispatch_pck10(
        Command::OpenPageByName {
            query: "History Target".to_string(),
        },
        &mut executor,
        &mut runtime_state,
        &config,
    );
    dispatch_pck10(
        Command::NavigateBack,
        &mut executor,
        &mut runtime_state,
        &config,
    );

    assert_eq!(
        executor.current_view_target(),
        crate::core::view_state::ViewTarget::SinglePage(PageKey::from_name("default"))
    );
    assert_eq!(runtime_state.viewport.scroll_offset(), 37);
}

#[test]
fn failed_keyboard_command_preserves_inactive_pane_runtime_state() {
    let (mut executor, mut runtime_state, config) = test_runtime_state_and_executor();
    let block = prime_dual_pane_document_mutation_runtime(&mut executor, &mut runtime_state);
    executor.set_editor_mode(crate::core::commands::EditorMode::Edit {
        cursor: crate::core::cursor::Cursor::new(block, "needle".len()),
        char_selection: None,
    });
    runtime_state
        .reference_pane_render
        .viewport
        .set_focus(block);
    runtime_state
        .reference_pane_render
        .viewport
        .cache_neighborhood(&PageKey::from_name("default"), vec![block]);
    runtime_state
        .reference_pane_render
        .viewport
        .set_scroll_offset(53);
    let renderer_scroll_before = runtime_state.reference_pane_render.viewport.scroll_offset();
    let inactive_before = executor.pane_state.reference().unwrap().clone();
    let history_before = executor.navigation_history.clone();
    assert!(
        runtime_state
            .reference_pane_render
            .viewport
            .has_cached_neighborhood()
    );
    let matches_before = runtime_state
        .reference_pane_render
        .page_search
        .match_count();

    let mut quick_open = QuickOpenState::new(20);
    let mut rename_page_dialog = RenamePageDialogState::new();
    let mut delete_page_dialog = DeletePageDialogState::new();
    let mut move_page_dialog = MovePageToWorkspaceDialogState::new();
    let mut should_render = false;
    assert!(matches!(
        dispatch_command_action(
            Command::DeleteForward,
            &mut executor,
            &mut runtime_state,
            &mut quick_open,
            &mut rename_page_dialog,
            &mut delete_page_dialog,
            &mut move_page_dialog,
            Path::new("/tmp"),
            &config,
            None,
            40,
            &mut should_render,
        ),
        CommandDispatchOutcome::Handled
    ));
    assert!(!should_render, "DeleteForward at end of block must fail");

    assert_eq!(executor.pane_state.reference().unwrap(), &inactive_before);
    assert_eq!(executor.navigation_history, history_before);
    assert_eq!(
        runtime_state.reference_pane_render.viewport.scroll_offset(),
        renderer_scroll_before
    );
    assert!(
        runtime_state
            .reference_pane_render
            .viewport
            .has_cached_neighborhood()
    );
    assert_eq!(
        runtime_state
            .reference_pane_render
            .page_search
            .match_count(),
        matches_before
    );
}

#[test]
fn explicit_non_mutation_keyboard_success_preserves_inactive_pane_runtime_state() {
    let (mut executor, mut runtime_state, config) = test_runtime_state_and_executor();
    let block = prime_dual_pane_document_mutation_runtime(&mut executor, &mut runtime_state);
    executor
        .document
        .get_block_mut(&block)
        .unwrap()
        .insert_text(0, "https://example.com ");
    executor.set_editor_mode(crate::core::commands::EditorMode::Edit {
        cursor: crate::core::cursor::Cursor::new(block, 8),
        char_selection: None,
    });
    runtime_state
        .reference_pane_render
        .viewport
        .set_focus(block);
    runtime_state
        .reference_pane_render
        .viewport
        .cache_neighborhood(&PageKey::from_name("default"), vec![block]);
    runtime_state
        .reference_pane_render
        .viewport
        .set_scroll_offset(61);
    let renderer_scroll_before = runtime_state.reference_pane_render.viewport.scroll_offset();
    let inactive_before = executor.pane_state.reference().unwrap().clone();
    let history_before = executor.navigation_history.clone();
    assert!(
        runtime_state
            .reference_pane_render
            .viewport
            .has_cached_neighborhood()
    );
    let non_mutating_command = Command::OpenActionableTargetInReferencePane;
    let core_result = executor.execute(non_mutating_command.clone());
    assert!(core_result.success);
    assert_eq!(core_result.shared_document_mutation, Some(false));
    let matches_before = runtime_state
        .reference_pane_render
        .page_search
        .match_count();

    dispatch_pck10(
        non_mutating_command,
        &mut executor,
        &mut runtime_state,
        &config,
    );

    assert_eq!(executor.pane_state.reference().unwrap(), &inactive_before);
    assert_eq!(executor.navigation_history, history_before);
    assert_eq!(
        runtime_state.reference_pane_render.viewport.scroll_offset(),
        renderer_scroll_before
    );
    assert!(
        runtime_state
            .reference_pane_render
            .viewport
            .has_cached_neighborhood()
    );
    assert_eq!(
        runtime_state
            .reference_pane_render
            .page_search
            .match_count(),
        matches_before
    );
}

#[test]
fn cycle_task_status_physical_sequence_works_on_plain_blocks() {
    let cases = [
        "Write docs",
        "",
        "# Heading",
        "```rust\nlet x = 1;\n```",
        "key:: value",
    ];
    for text in cases {
        let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
        let page = PageKey::from_name("default");
        let block = executor.document.create_block_with_text(text);
        executor.document.add_root_block_to_page(&page, block);
        crate::core::commands::test_helpers::set_cursor(&mut executor, block, 0);
        let mut keymap = Keymap::arrow_first();
        let mut autocomplete_ui = crate::ui::autocomplete::PageLinkAutocompleteUiState::new();

        dispatch_crossterm_key_through_root_for_test(
            crossterm::event::KeyEvent::new(
                crossterm::event::KeyCode::Char('t'),
                crossterm::event::KeyModifiers::CONTROL,
            ),
            &mut keymap,
            &mut executor,
            &mut runtime,
            &mut autocomplete_ui,
            &config,
        );

        assert_eq!(
            executor.document.get_block(&block).unwrap().text_content(),
            format!("TODO {text}"),
            "case {text:?}"
        );
    }
}

#[test]
fn cycle_task_status_physical_sequence_cycles_done_to_plain_to_todo() {
    let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
    let page = PageKey::from_name("default");
    let block = executor.document.create_block_with_text("DONE Write docs");
    executor.document.add_root_block_to_page(&page, block);
    crate::core::commands::test_helpers::set_cursor(&mut executor, block, 0);
    let mut keymap = Keymap::arrow_first();
    let mut autocomplete_ui = crate::ui::autocomplete::PageLinkAutocompleteUiState::new();

    for _ in 0..2 {
        dispatch_crossterm_key_through_root_for_test(
            crossterm::event::KeyEvent::new(
                crossterm::event::KeyCode::Char('t'),
                crossterm::event::KeyModifiers::CONTROL,
            ),
            &mut keymap,
            &mut executor,
            &mut runtime,
            &mut autocomplete_ui,
            &config,
        );
    }

    assert_eq!(
        executor.document.get_block(&block).unwrap().text_content(),
        "TODO Write docs"
    );
}

#[test]
fn cycle_task_status_physical_sequence_is_rejected_without_a_target() {
    let (mut executor, mut runtime, config) = test_runtime_state_and_executor();
    let page = PageKey::from_name("default");
    let block = executor.document.create_block_with_text("Write docs");
    executor.document.add_root_block_to_page(&page, block);
    crate::core::commands::test_helpers::set_selected_block(&mut executor, None);
    let mut keymap = Keymap::arrow_first();
    let mut autocomplete_ui = crate::ui::autocomplete::PageLinkAutocompleteUiState::new();

    dispatch_crossterm_key_through_root_for_test(
        crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::Char('t'),
            crossterm::event::KeyModifiers::CONTROL,
        ),
        &mut keymap,
        &mut executor,
        &mut runtime,
        &mut autocomplete_ui,
        &config,
    );

    assert_eq!(
        executor.document.get_block(&block).unwrap().text_content(),
        "Write docs"
    );
}

#[test]
fn click_reconciles_reference_pane_only_when_it_expands_an_ancestor() {
    let page = PageKey::from_name("default");

    // A click that expands nothing leaves both panes' caches alone.
    let (mut executor, mut runtime_state, config) = test_runtime_state_and_executor();
    let block = prime_dual_pane_document_mutation_runtime(&mut executor, &mut runtime_state);
    executor.document.clear_all_dirty_flags();
    runtime_state
        .reference_pane_render
        .viewport
        .set_focus(block);
    runtime_state
        .reference_pane_render
        .viewport
        .cache_neighborhood(&page, vec![block]);
    assert!(
        runtime_state
            .reference_pane_render
            .viewport
            .has_cached_neighborhood()
    );
    dispatch_pck10(
        Command::ClickToPosition {
            block_id: block,
            char_offset: 2,
        },
        &mut executor,
        &mut runtime_state,
        &config,
    );
    assert!(!executor.document.get_page(&page).unwrap().dirty);
    assert!(
        runtime_state
            .reference_pane_render
            .viewport
            .has_cached_neighborhood()
    );
    assert_eq!(
        runtime_state
            .reference_pane_render
            .page_search
            .match_count(),
        1
    );

    // A click below a collapsed ancestor expands it and refreshes both panes.
    let (mut executor, mut runtime_state, config) = test_runtime_state_and_executor();
    let parent = prime_dual_pane_document_mutation_runtime(&mut executor, &mut runtime_state);
    let child = executor.document.create_block();
    assert!(executor.document.set_parent(&child, Some(parent)));
    executor.document.get_block_mut(&parent).unwrap().collapsed = true;
    executor.document.clear_all_dirty_flags();
    runtime_state
        .reference_pane_render
        .viewport
        .set_focus(parent);
    runtime_state
        .reference_pane_render
        .viewport
        .cache_neighborhood(&page, vec![parent]);
    assert!(
        runtime_state
            .reference_pane_render
            .viewport
            .has_cached_neighborhood()
    );
    dispatch_pck10(
        Command::ClickToPosition {
            block_id: child,
            char_offset: 0,
        },
        &mut executor,
        &mut runtime_state,
        &config,
    );
    assert!(!executor.document.get_block(&parent).unwrap().collapsed);
    assert!(executor.document.get_page(&page).unwrap().dirty);
    assert!(
        !runtime_state
            .reference_pane_render
            .viewport
            .has_cached_neighborhood()
    );
}
