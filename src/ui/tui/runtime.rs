use crate::core::commands::{Command, EditorMode};
use crate::core::view_mode::ViewMode;
use crate::ui::input::{NormalizedKey, NormalizedKeyCode, is_printable_char};

use super::custom_keymap::CustomKeymap;
use super::labels::{action_label, format_key_sequence};
use super::{KeyAction, KeymapBindingDisplay, KeymapContext};

/// Preserve text input that is not a declarative command binding.
pub(super) fn unmatched_key_action(key: &NormalizedKey, context: &KeymapContext<'_>) -> KeyAction {
    let (NormalizedKeyCode::Char(character), modifiers) = (&key.code, &key.modifiers) else {
        return KeyAction::None;
    };
    if !matches!(context.mode, EditorMode::Edit { .. }) {
        return KeyAction::None;
    }

    let ordinary = !modifiers.ctrl && !modifiers.alt;
    let altgr = modifiers.ctrl && modifiers.alt;
    if (ordinary || altgr) && is_printable_char(*character) {
        KeyAction::Command(Command::InsertText {
            text: character.to_string(),
        })
    } else {
        KeyAction::None
    }
}

pub(super) fn available_bindings(
    custom: &CustomKeymap,
    context: &KeymapContext<'_>,
) -> Vec<KeymapBindingDisplay> {
    custom
        .effective_bindings(context)
        .filter(|binding| !matches!(binding.action, KeyAction::None))
        .map(|binding| {
            let action = effective_binding_action(&binding.action, context.view_mode);
            KeymapBindingDisplay {
                label: binding
                    .label
                    .clone()
                    .unwrap_or_else(|| action_label(&action)),
                keys: format_key_sequence(&binding.sequence),
                action,
            }
        })
        .collect()
}

fn effective_binding_action(action: &KeyAction, view_mode: &ViewMode) -> KeyAction {
    match action {
        KeyAction::Command(Command::EnterEditFromSelection)
            if matches!(
                view_mode,
                ViewMode::TasksOverview { .. }
                    | ViewMode::NamespaceTarget { .. }
                    | ViewMode::TagTarget { .. }
                    | ViewMode::PropertyKeyTarget { .. }
                    | ViewMode::PropertyValueTarget { .. }
            ) =>
        {
            KeyAction::Command(Command::OpenTaskSourceFromSelection)
        }
        _ => action.clone(),
    }
}
