use crate::app::runtime::input_dispatch::commands::dispatch_command_key_event;
use crate::app::runtime::input_dispatch::{RootInputEvent, dispatch_root_input_event};
use crate::app::runtime::state::AppRuntimeState;
use crate::core::commands::{CommandExecutor, EditorMode};
use crate::core::config::AppConfig;
use crate::core::cursor::Cursor;
use crate::core::document::{Document, PageKey};
use crate::core::index::LinkIndex;
use crate::core::view_mode::ViewMode;
use crate::ui::command_list::CommandListState;
use crate::ui::input::NormalizedKey;
use crate::ui::page_lifecycle_dialog::{
    DeletePageDialogState, MovePageToWorkspaceDialogState, RenamePageDialogState,
};
use crate::ui::quick_open::QuickOpenState;
use crate::ui::tui::Keymap;
use crate::ui::workspace_switcher::WorkspaceSwitcherState;
use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

struct TuiRuntimeHarness {
    executor: CommandExecutor,
    runtime: AppRuntimeState,
    config: AppConfig,
    keymap: Keymap,
    quick_open: QuickOpenState,
    command_list: CommandListState,
    workspace_switcher: WorkspaceSwitcherState,
    rename: RenamePageDialogState,
    delete: DeletePageDialogState,
    move_page: MovePageToWorkspaceDialogState,
    should_render: bool,
    wrap_width: usize,
}

impl TuiRuntimeHarness {
    fn new(example_body: &str, include_choices: bool) -> Self {
        let mut document = Document::new();
        let target_page = PageKey::from_name("Target");
        document.get_or_create_page("Target".to_owned());
        let target = document.create_block_with_text("target");
        document.add_root_block_to_page(&target_page, target);
        let source_page = PageKey::from_name("Template Source");
        document.get_or_create_page("Template Source".to_owned());
        for (name, text) in [
            ("Alpha", "First template <% cursor %>"),
            ("Example", example_body),
        ] {
            let template = document.create_block_with_text(&format!("template:: {name}"));
            document.add_root_block_to_page(&source_page, template);
            let body = document.create_block_with_text(text);
            document.set_parent(&body, Some(template));
        }
        if include_choices {
            for index in 0..10 {
                let template =
                    document.create_block_with_text(&format!("template:: Choice {index:02}"));
                document.add_root_block_to_page(&source_page, template);
            }
        }

        let cursor = Cursor::new(target, 0);
        let mut executor = CommandExecutor::with_document_and_cursor(
            document,
            cursor.clone(),
            Rc::new(RefCell::new(LinkIndex::new())),
            1000,
        );
        executor.set_editor_mode(EditorMode::Edit {
            cursor,
            char_selection: None,
        });
        executor.view_mode = ViewMode::SinglePage(target_page);
        let mut config =
            AppConfig::load_from_path(Path::new("/tmp/sinota-tui-template-picker-test.toml"));
        config.reload.enabled = false;
        let runtime =
            AppRuntimeState::new(&config, config.visual.clone(), Path::new("/tmp"), &executor);
        Self {
            executor,
            runtime,
            config,
            keymap: Keymap::arrow_first(),
            quick_open: QuickOpenState::new(20),
            command_list: CommandListState::new(),
            workspace_switcher: WorkspaceSwitcherState::new(),
            rename: RenamePageDialogState::new(),
            delete: DeletePageDialogState::new(),
            move_page: MovePageToWorkspaceDialogState::new(),
            should_render: false,
            wrap_width: 80,
        }
    }

    fn key(&mut self, key: KeyEvent) {
        let root_event = dispatch_root_input_event(
            Event::Key(key),
            &self.config,
            &mut self.executor,
            &mut self.runtime,
            &mut self.wrap_width,
            &mut self.should_render,
        );
        let RootInputEvent::KeyPress(key) = root_event else {
            panic!("root dispatcher did not classify keypress");
        };
        dispatch_command_key_event(
            &NormalizedKey::from_crossterm(key),
            &mut self.keymap,
            &mut self.executor,
            &mut self.runtime,
            &mut self.quick_open,
            &mut self.command_list,
            &mut self.workspace_switcher,
            &mut self.rename,
            &mut self.delete,
            &mut self.move_page,
            &[] as &[PathBuf],
            Path::new("/tmp"),
            &self.config,
            None,
            self.wrap_width,
            &mut self.should_render,
        );
    }
}

fn key(character: char) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(character), KeyModifiers::NONE)
}

fn ctrl_key(character: char) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(character), KeyModifiers::CONTROL)
}

#[test]
fn ctrl_k_i_picker_enter_applies_nonfirst_template_through_root_dispatch() {
    let mut harness = TuiRuntimeHarness::new("Inserted from second <% cursor %>", false);
    let original_target = harness.executor.active_block_id().unwrap();
    harness.key(ctrl_key('k'));
    assert!(harness.runtime.template_picker.is_none());
    harness.key(key('i'));
    assert!(harness.runtime.template_picker.is_some());
    harness.key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
    assert_eq!(
        harness.runtime.template_picker.as_ref().unwrap().selected(),
        1
    );
    harness.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));

    assert!(harness.runtime.template_picker.is_none());
    assert_eq!(
        harness
            .executor
            .document
            .get_block(&original_target)
            .unwrap()
            .text_content(),
        "target"
    );
    let focused = harness.executor.active_block_id().unwrap();
    assert_ne!(focused, original_target);
    assert!(
        harness
            .executor
            .document
            .get_block(&focused)
            .unwrap()
            .text_content()
            .starts_with("Inserted from second")
    );
    assert!(harness.runtime.flash_message.is_none());
}

#[test]
fn ctrl_k_i_invalid_template_uses_flash_without_alert_box() {
    let mut harness = TuiRuntimeHarness::new("Inserted <% invalid %>", false);
    harness.key(ctrl_key('k'));
    harness.key(key('i'));
    harness.key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
    harness.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));

    assert!(harness.runtime.flash_message.is_some());
    assert!(harness.executor.status_alert().is_none());
    assert!(harness.runtime.template_picker.is_none());
}

#[test]
fn picker_arrow_and_page_navigation_dispatches_all_directions() {
    let mut harness = TuiRuntimeHarness::new("Example body", true);
    harness.key(ctrl_key('k'));
    harness.key(key('i'));
    harness.key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
    assert_eq!(
        harness.runtime.template_picker.as_ref().unwrap().selected(),
        1
    );
    harness.key(KeyEvent::new(KeyCode::PageDown, KeyModifiers::NONE));
    assert_eq!(
        harness.runtime.template_picker.as_ref().unwrap().selected(),
        9
    );
    harness.key(KeyEvent::new(KeyCode::PageUp, KeyModifiers::NONE));
    assert_eq!(
        harness.runtime.template_picker.as_ref().unwrap().selected(),
        1
    );
    harness.key(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE));
    assert_eq!(
        harness.runtime.template_picker.as_ref().unwrap().selected(),
        0
    );
}

#[test]
fn command_list_f1_opens_through_root_dispatch() {
    let mut harness = TuiRuntimeHarness::new("Example body", false);
    harness.key(KeyEvent::new(KeyCode::F(1), KeyModifiers::NONE));
    assert!(harness.command_list.is_open());
}
