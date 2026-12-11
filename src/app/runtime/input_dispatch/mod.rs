pub(crate) mod autocomplete;
pub(crate) mod commands;
pub(crate) mod dialogs;
pub(crate) mod page_search;
pub(crate) mod table_editor;

use crossterm::event::{Event, KeyEvent, KeyEventKind, MouseEvent};
use std::time::Instant;

use crate::app::entry_helpers::effective_wrap_width;
use crate::app::runtime::state::AppRuntimeState;
use crate::core::commands::CommandExecutor;
use crate::core::config::AppConfig;

pub(crate) enum RootInputEvent {
    KeyPress(KeyEvent),
    Paste(String),
    Mouse(MouseEvent),
    Ignored,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TaskDialogRootEventOwnership {
    Unclaimed,
    Key,
    Consumed,
}

pub(crate) fn preprocess_task_dialog_root_event(
    event: &RootInputEvent,
    runtime_state: &mut AppRuntimeState,
    keymap: &mut crate::ui::tui::Keymap,
    pending_alt_escape: &mut Option<Instant>,
) -> TaskDialogRootEventOwnership {
    match event {
        RootInputEvent::KeyPress(_) if dialogs::task_property_dialog_is_open(runtime_state) => {
            keymap.clear_pending();
            *pending_alt_escape = None;
            TaskDialogRootEventOwnership::Key
        }
        RootInputEvent::Paste(payload)
            if dialogs::dispatch_task_due_dialog_paste(payload, runtime_state) =>
        {
            TaskDialogRootEventOwnership::Consumed
        }
        RootInputEvent::Mouse(_) if dialogs::task_dialog_owns_mouse(runtime_state) => {
            TaskDialogRootEventOwnership::Consumed
        }
        _ => TaskDialogRootEventOwnership::Unclaimed,
    }
}

pub(crate) fn dispatch_root_input_event(
    event: Event,
    config: &AppConfig,
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
    current_wrap_width: &mut usize,
    should_render: &mut bool,
) -> RootInputEvent {
    match event {
        Event::Resize(width, height) => {
            let new_wrap_width = effective_wrap_width(width, &config.editor);
            if new_wrap_width != *current_wrap_width {
                *current_wrap_width = new_wrap_width;
                executor.set_wrap_width(*current_wrap_width);
            }

            // Even if width is unchanged, keep layout/cache invalidation behavior.
            let resize_inv = executor.handle_resize();
            runtime_state
                .wrap_cache
                .apply_invalidations(&resize_inv.invalidations);
            runtime_state
                .highlight_cache
                .apply_invalidations(&resize_inv.invalidations);
            if let Some(chooser) = runtime_state.code_copy_chooser.as_mut() {
                chooser.set_viewport_height(
                    crate::app::runtime::render_cycle::chooser_viewport_height(
                        ratatui::prelude::Rect::new(0, 0, width, height),
                    ),
                );
            }
            RootInputEvent::Ignored
        }
        Event::Key(key_event) => {
            if key_event.kind != KeyEventKind::Press {
                *should_render = false;
                RootInputEvent::Ignored
            } else {
                RootInputEvent::KeyPress(key_event)
            }
        }
        Event::Paste(text) => RootInputEvent::Paste(text),
        Event::Mouse(mouse_event) => RootInputEvent::Mouse(mouse_event),
        _ => RootInputEvent::Ignored,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::path::Path;
    use std::rc::Rc;

    use crate::core::index::LinkIndex;

    #[test]
    fn terminal_paste_event_preserves_its_payload_during_root_classification() {
        let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
        let config = AppConfig::load_from_path(Path::new("/tmp/sinota-terminal-paste.toml"));
        let mut runtime_state =
            AppRuntimeState::new(&config, config.visual.clone(), Path::new("/tmp"), &executor);
        let mut wrap_width = 80;
        let mut should_render = false;

        let event = dispatch_root_input_event(
            Event::Paste("terminal payload".to_string()),
            &config,
            &mut executor,
            &mut runtime_state,
            &mut wrap_width,
            &mut should_render,
        );

        assert!(matches!(event, RootInputEvent::Paste(payload) if payload == "terminal payload"));
    }

    #[test]
    fn resize_updates_code_copy_chooser_page_size_without_render_mutation() {
        let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
        let config = AppConfig::load_from_path(Path::new("/tmp/sinota-chooser-resize.toml"));
        let mut runtime_state =
            AppRuntimeState::new(&config, config.visual.clone(), Path::new("/tmp"), &executor);
        let source = (0..20)
            .map(|index| format!("`code{index}`"))
            .collect::<Vec<_>>()
            .join(" ");
        runtime_state.code_copy_chooser = crate::ui::code_copy_chooser::CodeCopyChooserState::new(
            crate::core::document::BlockId::new(),
            &source,
        );
        let mut wrap_width = 80;
        let mut should_render = true;

        dispatch_root_input_event(
            Event::Resize(100, 20),
            &config,
            &mut executor,
            &mut runtime_state,
            &mut wrap_width,
            &mut should_render,
        );
        let chooser = runtime_state.code_copy_chooser.as_mut().unwrap();
        chooser.page(1);
        assert_eq!(chooser.selected(), 8);

        dispatch_root_input_event(
            Event::Resize(100, 10),
            &config,
            &mut executor,
            &mut runtime_state,
            &mut wrap_width,
            &mut should_render,
        );
        let chooser = runtime_state.code_copy_chooser.as_mut().unwrap();
        chooser.page(1);
        assert_eq!(chooser.selected(), 10);
        assert!(chooser.visible_range(2).contains(&chooser.selected()));
        chooser.page(-1);
        assert_eq!(chooser.selected(), 8);
        assert!(chooser.visible_range(2).contains(&chooser.selected()));
    }
}
