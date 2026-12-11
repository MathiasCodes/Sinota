use crate::ui::keymap_config::{
    BindingCondition, KeymapMode, KeymapView, LinkCondition, PageKind, SelectionCondition,
    StandardBindingApplicability, TableEditorCondition, command_registry,
    key_action_spec_from_registry_entry, validate_key_sequence,
};

use super::KeyAction;
use super::custom_keymap::{BuiltInBindingIdentity, CustomBinding};
use super::key_action_from_registry_spec;

fn unconstrained_user_condition() -> BindingCondition {
    BindingCondition {
        mode: KeymapMode::Any,
        view: KeymapView::Any,
        selection: SelectionCondition::Any,
        has_link: LinkCondition::Any,
        page_kind: PageKind::Any,
        table_editor: TableEditorCondition::Any,
    }
}

/// Materialise the complete built-in map from the typed command registry.
///
/// Every declaration defect is returned to the construction boundary; callers
/// treat such an error as a repository defect rather than silently omitting it.
pub(super) fn default_binding_specs() -> Result<Vec<CustomBinding>, String> {
    let mut bindings = Vec::new();

    for entry in command_registry() {
        if entry.intentionally_unbound {
            if !entry.standard_sequences.is_empty() {
                return Err(format!(
                    "intentionally unbound command '{}' declares a standard sequence",
                    entry.id
                ));
            }
            continue;
        }
        if entry.standard_sequences.is_empty() {
            return Err(format!(
                "bound command '{}' declares no standard sequence",
                entry.id
            ));
        }

        let action = key_action_from_registry_spec(key_action_spec_from_registry_entry(entry, 0));
        if matches!(action, KeyAction::None) {
            return Err(format!(
                "command '{}' could not be materialised as a key action",
                entry.id
            ));
        }

        for (sequence_ordinal, declaration) in entry.standard_sequences.iter().enumerate() {
            let sequence = validate_key_sequence(declaration.keys)
                .map_err(|error| format!("command '{}': {error}", entry.id))?;
            let applicability = StandardBindingApplicability::parse_all(declaration.applicability)
                .map_err(|error| format!("command '{}': {error}", entry.id))?;
            let identity = BuiltInBindingIdentity {
                command_id: entry.id,
                sequence_ordinal,
                sequence: sequence.clone(),
                applicability,
            };
            if bindings.iter().any(|binding: &CustomBinding| {
                binding.built_in_identity.as_ref() == Some(&identity)
            }) {
                return Err(format!(
                    "duplicate built-in binding identity for '{}' sequence {}",
                    entry.id, sequence_ordinal
                ));
            }
            bindings.push(CustomBinding {
                sequence,
                action: action.clone(),
                condition: unconstrained_user_condition(),
                label: None,
                built_in_identity: Some(identity),
            });
        }
    }

    Ok(bindings)
}
