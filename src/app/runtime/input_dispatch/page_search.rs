use crate::app::main_loop_helpers::{
    RegistryActionDispatchEvaluation, evaluate_registry_action_for_dispatch,
};
use crate::app::runtime::state::AppRuntimeState;
use crate::core::commands::{Command, CommandExecutor};
use crate::ui::input::{NormalizedKey, NormalizedKeyCode, is_printable_char};
use crate::ui::tui::{KeyAction, Keymap, KeymapContext, KeymapInputOwner};

pub(crate) fn dispatch_page_search_key_event(
    normalized: &NormalizedKey,
    keymap: &mut Keymap,
    executor: &mut CommandExecutor,
    runtime_state: &mut AppRuntimeState,
) -> bool {
    if !runtime_state.page_search.is_open() {
        return false;
    }
    keymap.clear_pending();

    let mut keymap_context = KeymapContext::from_executor(executor, false, false, false);
    keymap_context.input_owner = KeymapInputOwner::ViewSearch;
    let owner_action = keymap.map_direct_with_full_context(normalized, &keymap_context);

    let handled = match (&normalized.code, &normalized.modifiers) {
        (NormalizedKeyCode::Escape, m) if !m.ctrl && !m.alt && !m.shift => {
            runtime_state.page_search.close();
            true
        }
        (NormalizedKeyCode::Backspace, m) if !m.ctrl && !m.alt => {
            runtime_state.page_search.backspace(executor);
            true
        }
        (NormalizedKeyCode::Delete, m) if !m.ctrl && !m.alt => {
            runtime_state.page_search.delete(executor);
            true
        }
        (NormalizedKeyCode::Left, m) if !m.ctrl && !m.alt && !m.shift => {
            runtime_state.page_search.move_left();
            true
        }
        (NormalizedKeyCode::Right, m) if !m.ctrl && !m.alt && !m.shift => {
            runtime_state.page_search.move_right();
            true
        }
        (NormalizedKeyCode::Home, m) if !m.ctrl && !m.alt => {
            runtime_state.page_search.move_home();
            true
        }
        (NormalizedKeyCode::End, m) if !m.ctrl && !m.alt => {
            runtime_state.page_search.move_end();
            true
        }
        _ if owner_action == KeyAction::Command(Command::FindNextMatch) => {
            if let RegistryActionDispatchEvaluation::Rejected(message) =
                evaluate_registry_action_for_dispatch(
                    &owner_action,
                    executor,
                    runtime_state.table_editor.is_some(),
                    &runtime_state.page_search,
                )
            {
                runtime_state.flash_message = Some(message);
                runtime_state.flash_pending_clear = true;
                return true;
            }
            runtime_state.page_search.find_next(executor);
            true
        }
        _ if owner_action == KeyAction::Command(Command::FindPreviousMatch) => {
            if let RegistryActionDispatchEvaluation::Rejected(message) =
                evaluate_registry_action_for_dispatch(
                    &owner_action,
                    executor,
                    runtime_state.table_editor.is_some(),
                    &runtime_state.page_search,
                )
            {
                runtime_state.flash_message = Some(message);
                runtime_state.flash_pending_clear = true;
                return true;
            }
            runtime_state.page_search.find_previous(executor);
            true
        }
        (NormalizedKeyCode::Char(ch), m) if !m.ctrl && !m.alt && is_printable_char(*ch) => {
            runtime_state.page_search.insert_char(*ch, executor);
            true
        }
        _ => true,
    };

    if handled {
        runtime_state.wrap_cache.clear();
        runtime_state.viewport.invalidate_cache();
        runtime_state.page_search.sync_view(executor);
    }

    handled
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::path::Path;
    use std::rc::Rc;

    use crate::core::config::AppConfig;
    use crate::core::index::LinkIndex;

    fn test_runtime() -> (CommandExecutor, AppRuntimeState) {
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let executor = CommandExecutor::new(link_index, 1000);
        let config = AppConfig::default();
        let runtime_state =
            AppRuntimeState::new(&config, config.visual.clone(), Path::new("/tmp"), &executor);
        (executor, runtime_state)
    }

    #[test]
    fn pck18c_page_search_rejects_find_navigation_without_matches() {
        let (mut executor, mut runtime_state) = test_runtime();
        assert!(runtime_state.page_search.open(&mut executor));
        let mode_before = executor.editor_mode();

        assert!(dispatch_page_search_key_event(
            &NormalizedKey::bare(NormalizedKeyCode::F(3)),
            &mut Keymap::arrow_first(),
            &mut executor,
            &mut runtime_state,
        ));

        assert_eq!(executor.editor_mode(), mode_before);
        assert_eq!(
            runtime_state.flash_message,
            Some("Next Match is not available in the current context".to_string())
        );
    }

    #[test]
    fn pck18c_page_search_executes_find_navigation_with_a_match() {
        let (mut executor, mut runtime_state) = test_runtime();
        let block = executor.active_block_id().expect("default active block");
        executor
            .document
            .get_block_mut(&block)
            .expect("default block")
            .insert_text(0, "needle");
        assert!(runtime_state.page_search.open(&mut executor));
        assert!(runtime_state.page_search.insert_char('n', &mut executor));

        assert!(dispatch_page_search_key_event(
            &NormalizedKey::bare(NormalizedKeyCode::F(3)),
            &mut Keymap::arrow_first(),
            &mut executor,
            &mut runtime_state,
        ));

        assert_eq!(runtime_state.page_search.match_count(), 1);
        assert!(runtime_state.flash_message.is_none());
    }
}
