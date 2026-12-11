use crate::core::commands::EditorMode;
use crate::core::view_mode::ViewMode;
use crate::ui::input::{NormalizedKey, canonical_keymap_identity, format_key_for_keymap};
use crate::ui::keymap_config::{
    AppAction, BindingCondition, DisabledActionSpec, KeyActionSpec, KeyBindingSpec, KeymapConfig,
    KeymapConflictReason, KeymapConflictRelationship, KeymapMode, KeymapStartupWarning, KeymapView,
    LinkCondition, PageKind, SelectionCondition, StandardBindingApplicability,
    TableEditorCondition, command_registry_entry_for_app_action,
    command_registry_entry_for_command, parse_command_id,
};
use crate::ui::which_key::{EffectivePendingCandidate, EffectivePendingSnapshot};

use std::cell::RefCell;
use std::collections::HashSet;

use super::default_bindings::default_binding_specs;
use super::labels::{action_label, format_key};
use super::{KeyAction, KeymapContext, KeymapDialog, KeymapInputOwner};

#[derive(Debug, Default)]
pub(super) struct CustomKeymap {
    pub(super) bindings: Vec<CustomBinding>,
    default_bindings: Vec<CustomBinding>,
    pub(super) disabled_actions: Vec<DisabledAction>,
    replaced_actions: Vec<ReplacedAction>,
    pending: RefCell<Option<PendingSequence>>,
}

#[derive(Debug, Clone)]
pub(super) struct CustomBinding {
    pub(super) sequence: Vec<NormalizedKey>,
    pub(super) action: KeyAction,
    pub(super) condition: BindingCondition,
    pub(super) label: Option<String>,
    pub(super) built_in_identity: Option<BuiltInBindingIdentity>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct BuiltInBindingIdentity {
    pub(super) command_id: &'static str,
    pub(super) sequence_ordinal: usize,
    pub(super) sequence: Vec<NormalizedKey>,
    pub(super) applicability: Vec<StandardBindingApplicability>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BindingSource {
    Custom,
    Default,
}

/// The two binding vectors are immutable after construction, making their
/// source-local construction indexes stable for the lifetime of the keymap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct BindingIdentity {
    source: BindingSource,
    construction_index: usize,
}

#[derive(Debug, Clone, Copy)]
struct MatchingCandidate<'a> {
    binding: &'a CustomBinding,
    identity: BindingIdentity,
}

#[derive(Debug, Clone)]
struct PendingCandidate {
    binding: CustomBinding,
    identity: BindingIdentity,
}

#[derive(Debug, Clone)]
pub(super) struct PendingSequence {
    entered: Vec<NormalizedKey>,
    candidates: Vec<PendingCandidate>,
    pub(super) display_key: String,
    pub(super) available_keys: Vec<(String, String)>,
}

#[derive(Debug, Clone)]
pub(super) struct DisabledAction {
    pub(super) action: KeyAction,
    pub(super) condition: BindingCondition,
}

#[derive(Debug, Clone)]
pub(super) struct ReplacedAction {
    pub(super) action: KeyAction,
    pub(super) condition: BindingCondition,
}

#[derive(Clone)]
struct UserBindingEntry {
    command_id: String,
    bindings: Vec<CustomBinding>,
}

pub(super) enum CustomMapResult {
    NoMatch,
    Consumed(KeyAction),
    PendingMiss,
}

impl CustomKeymap {
    pub(super) fn from_config(config: &KeymapConfig) -> (Self, Vec<KeymapStartupWarning>) {
        let builtin_bindings = default_binding_specs()
            .expect("typed command registry must define a valid standard keymap");
        Self::from_config_with_builtin_bindings(config, builtin_bindings)
    }

    #[cfg(test)]
    pub(super) fn from_config_with_test_defaults(
        config: &KeymapConfig,
        defaults: &KeymapConfig,
    ) -> (Self, Vec<KeymapStartupWarning>) {
        let builtin_bindings = defaults
            .commands
            .iter()
            .flat_map(|command| {
                KeyBindingSpec::from_command_config(command)
                    .expect("test default binding config should be valid")
            })
            .map(CustomBinding::from_spec)
            .collect();
        Self::from_config_with_builtin_bindings(config, builtin_bindings)
    }

    fn from_config_with_builtin_bindings(
        config: &KeymapConfig,
        builtin_bindings: Vec<CustomBinding>,
    ) -> (Self, Vec<KeymapStartupWarning>) {
        validate_builtin_bindings(&builtin_bindings);
        let mut disabled_actions = Vec::new();
        let mut user_entries = Vec::new();
        let mut warnings = Vec::new();

        for command in &config.commands {
            if command.disabled {
                if let Ok(action) = parse_action_for_command(command) {
                    for condition in expand_command_conditions(command) {
                        disabled_actions.push(DisabledAction {
                            action: action.clone(),
                            condition,
                        });
                    }
                } else {
                    eprintln!("Warning: Invalid keymap command '{}'", command.command_id);
                    warnings.push(KeymapStartupWarning::InvalidCommandEntry {
                        command_id: command.command_id.clone(),
                        reason: "unknown command".to_string(),
                    });
                }
                continue;
            }

            let specs = match KeyBindingSpec::from_command_config(command) {
                Ok(specs) => specs,
                Err(err) => {
                    eprintln!(
                        "Warning: Invalid keymap command '{}': {}",
                        command.command_id, err
                    );
                    warnings.push(KeymapStartupWarning::InvalidCommandEntry {
                        command_id: command.command_id.clone(),
                        reason: err.to_string(),
                    });
                    continue;
                }
            };

            let candidate_bindings: Vec<CustomBinding> =
                specs.into_iter().map(CustomBinding::from_spec).collect();
            user_entries.push(UserBindingEntry {
                command_id: command.command_id.clone(),
                bindings: candidate_bindings,
            });
        }

        let rejected = reject_conflicting_user_entries(&user_entries, &mut warnings);
        let (bindings, replaced_actions) = resolve_effective_user_bindings(
            &user_entries,
            &rejected,
            if config.keymap.disable_defaults {
                &[]
            } else {
                &builtin_bindings
            },
            &disabled_actions,
            &mut warnings,
        );

        (
            Self {
                bindings,
                default_bindings: if config.keymap.disable_defaults {
                    Vec::new()
                } else {
                    builtin_bindings
                },
                disabled_actions,
                replaced_actions,
                pending: RefCell::new(None),
            },
            warnings,
        )
    }

    pub(super) fn map(
        &mut self,
        key: &NormalizedKey,
        context: &KeymapContext<'_>,
    ) -> CustomMapResult {
        let direct_key = canonical_keymap_identity(key, false);
        if let Some(pending) = self.pending.get_mut().take() {
            let continuation_key = canonical_keymap_identity(key, true);
            let mut entered = pending.entered.clone();
            entered.push(continuation_key);
            let matching = self
                .matching_sequences(&entered, context)
                .filter(|candidate| {
                    pending
                        .candidates
                        .iter()
                        .any(|original| same_pending_command_identity(original, candidate))
                })
                .collect::<Vec<_>>();

            if let Some(binding) = matching
                .iter()
                .find(|candidate| candidate.binding.sequence.len() == entered.len())
            {
                return CustomMapResult::Consumed(binding.binding.action.clone());
            }
            if matching
                .iter()
                .any(|candidate| candidate.binding.sequence.len() > entered.len())
            {
                *self.pending.get_mut() = Some(self.pending_sequence(&entered, matching));
                return CustomMapResult::Consumed(KeyAction::None);
            }

            return CustomMapResult::PendingMiss;
        }

        if let Some(pending) = self.try_start_pending(&direct_key, context) {
            *self.pending.get_mut() = Some(pending);
            return CustomMapResult::Consumed(KeyAction::None);
        }

        let direct_sequence = [direct_key];
        if let Some(binding) = self
            .matching_sequences(&direct_sequence, context)
            .find(|candidate| candidate.binding.sequence.len() == 1)
        {
            return CustomMapResult::Consumed(binding.binding.action.clone());
        }

        CustomMapResult::NoMatch
    }

    /// Reevaluate pending candidates against the current runtime context without
    /// interpreting another key. Candidates retain their original binding identity
    /// so a context change cannot substitute a newly matching sequence.
    pub(super) fn reevaluate_pending(&self, context: &KeymapContext<'_>) {
        let Some(pending) = self.pending.borrow_mut().take() else {
            return;
        };
        let candidates: Vec<PendingCandidate> = self
            .matching_sequences(&pending.entered, context)
            .filter(|candidate| {
                pending
                    .candidates
                    .iter()
                    .any(|original| same_candidate_identity(original, candidate))
            })
            .map(PendingCandidate::from)
            .collect();
        if candidates.is_empty() {
            return;
        }

        let next_index = pending.entered.len();
        let available_keys = candidates
            .iter()
            .filter(|candidate| candidate.binding.sequence.len() > next_index)
            .map(|candidate| {
                let binding = &candidate.binding;
                (
                    format_key(&binding.sequence[next_index]),
                    binding
                        .label
                        .clone()
                        .unwrap_or_else(|| action_label(&binding.action)),
                )
            })
            .collect();
        *self.pending.borrow_mut() = Some(PendingSequence {
            display_key: pending.display_key,
            entered: pending.entered,
            candidates,
            available_keys,
        });
    }

    pub(super) fn map_direct(&self, key: &NormalizedKey, context: &KeymapContext<'_>) -> KeyAction {
        let direct_key = canonical_keymap_identity(key, false);
        let direct_sequence = [direct_key];
        self.matching_sequences(&direct_sequence, context)
            .find(|candidate| candidate.binding.sequence.len() == 1)
            .map(|candidate| candidate.binding.action.clone())
            .unwrap_or(KeyAction::None)
    }

    fn try_start_pending(
        &self,
        key: &NormalizedKey,
        context: &KeymapContext<'_>,
    ) -> Option<PendingSequence> {
        let entered = vec![key.clone()];
        if !self
            .matching_sequences(&entered, context)
            .any(|candidate| candidate.binding.sequence.len() > entered.len())
        {
            return None;
        }

        let matching = self.matching_sequences(&entered, context).collect();
        Some(self.pending_sequence(&entered, matching))
    }

    fn matching_sequences<'a>(
        &'a self,
        entered: &'a [NormalizedKey],
        context: &'a KeymapContext<'a>,
    ) -> impl Iterator<Item = MatchingCandidate<'a>> + 'a {
        let custom = self
            .bindings
            .iter()
            .enumerate()
            .map(|(construction_index, binding)| MatchingCandidate {
                binding,
                identity: BindingIdentity {
                    source: BindingSource::Custom,
                    construction_index,
                },
            });
        let defaults =
            self.default_bindings
                .iter()
                .enumerate()
                .map(|(construction_index, binding)| MatchingCandidate {
                    binding,
                    identity: BindingIdentity {
                        source: BindingSource::Default,
                        construction_index,
                    },
                });
        custom.chain(defaults).filter(move |candidate| {
            candidate.binding.sequence.starts_with(entered)
                && self.is_effective_candidate(candidate, context)
        })
    }

    pub(super) fn effective_bindings<'a>(
        &'a self,
        context: &'a KeymapContext<'a>,
    ) -> impl Iterator<Item = &'a CustomBinding> + 'a {
        let custom = self
            .bindings
            .iter()
            .enumerate()
            .map(|(construction_index, binding)| MatchingCandidate {
                binding,
                identity: BindingIdentity {
                    source: BindingSource::Custom,
                    construction_index,
                },
            });
        let defaults =
            self.default_bindings
                .iter()
                .enumerate()
                .map(|(construction_index, binding)| MatchingCandidate {
                    binding,
                    identity: BindingIdentity {
                        source: BindingSource::Default,
                        construction_index,
                    },
                });
        custom
            .chain(defaults)
            .filter(move |candidate| self.is_effective_candidate(candidate, context))
            .map(|candidate| candidate.binding)
    }

    fn is_effective_candidate(
        &self,
        candidate: &MatchingCandidate<'_>,
        context: &KeymapContext<'_>,
    ) -> bool {
        let binding = &candidate.binding;
        binding.matches(context)
            && (candidate.identity.source == BindingSource::Custom
                || (!self.is_disabled(&binding.action, context)
                    && !self.is_replaced(&binding.action, context)))
    }

    fn pending_sequence(
        &self,
        entered: &[NormalizedKey],
        matching: Vec<MatchingCandidate<'_>>,
    ) -> PendingSequence {
        let next_index = entered.len();
        let available_keys = matching
            .iter()
            .filter(|candidate| candidate.binding.sequence.len() > next_index)
            .map(|candidate| {
                let binding = &candidate.binding;
                (
                    format_key(&binding.sequence[next_index]),
                    binding
                        .label
                        .clone()
                        .unwrap_or_else(|| action_label(&binding.action)),
                )
            })
            .collect();
        PendingSequence {
            display_key: entered.iter().map(format_key).collect::<Vec<_>>().join(" "),
            candidates: matching.into_iter().map(PendingCandidate::from).collect(),
            entered: entered.to_vec(),
            available_keys,
        }
    }

    pub(super) fn clear_pending(&mut self) {
        *self.pending.get_mut() = None;
    }

    pub(super) fn has_pending(&self) -> bool {
        self.pending.borrow().is_some()
    }

    pub(super) fn pending_info(&self) -> Option<PendingSequence> {
        self.pending.borrow().clone()
    }

    /// Return the current matcher-owned pending state for read-only presentation.
    ///
    /// `PendingSequence::candidates` already contains only the bindings that
    /// survived effective matching and any pending-context reevaluation. Keep
    /// those original bindings intact here so presentation consumers do not
    /// repeat matching or recover command identities from display labels.
    pub(super) fn effective_pending_snapshot(
        &self,
        command_available: &dyn Fn(&str) -> bool,
    ) -> Option<EffectivePendingSnapshot> {
        self.pending.borrow().as_ref().and_then(|pending| {
            let next_index = pending.entered.len();
            let candidates: Vec<_> = pending
                .candidates
                .iter()
                .filter(|candidate| candidate.binding.sequence.len() > next_index)
                .map(|candidate| {
                    let binding = &candidate.binding;
                    (
                        binding.sequence[next_index].clone(),
                        command_id_for_action(&binding.action),
                    )
                })
                .filter(|(_, command_id)| command_available(command_id))
                .map(|(next_key, command_id)| EffectivePendingCandidate::new(next_key, command_id))
                .collect();
            (!candidates.is_empty())
                .then(|| EffectivePendingSnapshot::new(pending.entered.clone(), candidates))
        })
    }

    #[cfg(test)]
    pub(super) fn consumer_visible_builtin_bindings(
        &self,
    ) -> Vec<super::ConsumerVisibleBuiltInBinding> {
        self.default_bindings
            .iter()
            .map(|binding| {
                let identity = binding
                    .built_in_identity
                    .as_ref()
                    .expect("every production default has registry identity");
                super::ConsumerVisibleBuiltInBinding {
                    command_id: identity.command_id,
                    sequence_ordinal: identity.sequence_ordinal,
                    sequence: identity.sequence.clone(),
                    action: binding.action.clone(),
                    applicability: identity.applicability.clone(),
                }
            })
            .collect()
    }

    pub(super) fn is_disabled(&self, action: &KeyAction, context: &KeymapContext<'_>) -> bool {
        self.disabled_actions.iter().any(|disabled| {
            disabled.action == *action && matches_user_condition(disabled.condition, context)
        })
    }

    pub(super) fn is_replaced(&self, action: &KeyAction, context: &KeymapContext<'_>) -> bool {
        self.replaced_actions.iter().any(|replaced| {
            replaced.action == *action && matches_user_condition(replaced.condition, context)
        })
    }
}

impl CustomBinding {
    fn from_spec(spec: KeyBindingSpec) -> Self {
        Self {
            sequence: spec.sequence,
            action: key_action_from_spec(spec.action),
            condition: spec.condition,
            label: spec.label,
            built_in_identity: None,
        }
    }

    pub(super) fn matches(&self, context: &KeymapContext<'_>) -> bool {
        self.built_in_identity.as_ref().map_or_else(
            || matches_user_condition(self.condition, context),
            |identity| matches_standard_applicability(&identity.applicability, context),
        )
    }
}

impl From<MatchingCandidate<'_>> for PendingCandidate {
    fn from(candidate: MatchingCandidate<'_>) -> Self {
        Self {
            binding: candidate.binding.clone(),
            identity: candidate.identity,
        }
    }
}

fn same_candidate_identity(left: &PendingCandidate, right: &MatchingCandidate<'_>) -> bool {
    left.identity == right.identity
}

/// A continuation key may carry the same command across a simultaneous context
/// transition. Context-only reevaluation uses exact row identity instead.
fn same_pending_command_identity(left: &PendingCandidate, right: &MatchingCandidate<'_>) -> bool {
    left.identity.source == right.identity.source
        && left.binding.sequence == right.binding.sequence
        && left.binding.action == right.binding.action
}

impl DisabledAction {
    fn from_spec(spec: DisabledActionSpec) -> Self {
        Self {
            action: key_action_from_spec(spec.action),
            condition: spec.condition,
        }
    }
}

fn parse_action_for_command(
    command: &crate::ui::keymap_config::CommandBindingConfig,
) -> Result<KeyAction, String> {
    parse_command_id(&command.command_id).map(key_action_from_spec)
}

fn expand_command_conditions(
    command: &crate::ui::keymap_config::CommandBindingConfig,
) -> Vec<BindingCondition> {
    let mut conditions = Vec::new();
    let modes = if command.when.mode.is_empty() {
        vec![KeymapMode::Any]
    } else {
        command.when.mode.clone()
    };
    let views = if command.when.view.is_empty() {
        vec![KeymapView::Any]
    } else {
        command.when.view.clone()
    };
    let selections = if command.when.selection.is_empty() {
        vec![SelectionCondition::Any]
    } else {
        command.when.selection.clone()
    };

    for mode in modes {
        for view in &views {
            for selection in &selections {
                conditions.push(BindingCondition {
                    mode,
                    view: *view,
                    selection: *selection,
                    has_link: command.when.has_link,
                    page_kind: if command.when.page_kind.is_empty() {
                        crate::ui::keymap_config::PageKind::Any
                    } else {
                        command.when.page_kind[0]
                    },
                    table_editor: command.when.table_editor,
                });
            }
        }
    }

    if !command.when.page_kind.is_empty() {
        let page_kinds = command.when.page_kind.clone();
        let mut expanded = Vec::new();
        for page_kind in page_kinds {
            for condition in &conditions {
                expanded.push(BindingCondition {
                    page_kind,
                    ..*condition
                });
            }
        }
        expanded
    } else {
        conditions
    }
}

#[derive(Clone)]
struct BindingConflict {
    left: CustomBinding,
    right: CustomBinding,
    relationship: KeymapConflictRelationship,
}

fn reject_conflicting_user_entries(
    entries: &[UserBindingEntry],
    warnings: &mut Vec<KeymapStartupWarning>,
) -> HashSet<usize> {
    let mut graph = vec![Vec::new(); entries.len()];
    let mut self_conflicts = Vec::new();
    for (left_index, left) in entries.iter().enumerate() {
        for (right_index, right) in entries.iter().enumerate().skip(left_index + 1) {
            if let Some(conflict) = entry_conflict(left, right) {
                graph[left_index].push((right_index, conflict.clone()));
                graph[right_index].push((left_index, conflict));
            }
        }
        if let Some(conflict) = bindings_conflict_pair(&left.bindings, &left.bindings, true) {
            self_conflicts.push((left_index, conflict));
        }
    }

    let mut rejected = HashSet::new();
    let mut visited = vec![false; entries.len()];
    for start in 0..entries.len() {
        let self_conflict = self_conflicts.iter().find(|(index, _)| *index == start);
        if visited[start] || (graph[start].is_empty() && self_conflict.is_none()) {
            continue;
        }
        let mut stack = vec![start];
        let mut component = Vec::new();
        let mut evidence = self_conflict.map(|(_, conflict)| conflict.clone());
        visited[start] = true;
        while let Some(index) = stack.pop() {
            component.push(index);
            for (neighbor, conflict) in &graph[index] {
                evidence.get_or_insert_with(|| conflict.clone());
                if !visited[*neighbor] {
                    visited[*neighbor] = true;
                    stack.push(*neighbor);
                }
            }
        }
        let evidence = evidence.expect("conflicting user component has evidence");
        let mut command_ids = component
            .iter()
            .map(|index| entries[*index].command_id.clone())
            .collect::<Vec<_>>();
        command_ids.sort();
        for index in component {
            rejected.insert(index);
            warnings.push(conflict_warning(
                command_ids.clone(),
                &evidence,
                KeymapConflictReason::UserConflictSet,
            ));
        }
    }
    rejected
}

fn resolve_effective_user_bindings(
    entries: &[UserBindingEntry],
    rejected: &HashSet<usize>,
    defaults: &[CustomBinding],
    disabled_actions: &[DisabledAction],
    warnings: &mut Vec<KeymapStartupWarning>,
) -> (Vec<CustomBinding>, Vec<ReplacedAction>) {
    let mut rejected = rejected.clone();
    loop {
        let (bindings, replaced_actions) = accepted_user_bindings(entries, &rejected);
        let mut newly_rejected = Vec::new();
        for (index, entry) in entries.iter().enumerate() {
            if rejected.contains(&index) {
                continue;
            }
            if let Some(conflict) = entry.bindings.iter().find_map(|candidate| {
                defaults.iter().find_map(|default_binding| {
                    if default_binding.action == candidate.action
                        || is_default_suppressed(
                            default_binding,
                            disabled_actions,
                            &replaced_actions,
                        )
                    {
                        None
                    } else {
                        binding_conflict(candidate, default_binding)
                    }
                })
            }) {
                newly_rejected.push((index, conflict));
            }
        }
        if newly_rejected.is_empty() {
            return (bindings, replaced_actions);
        }
        for (index, conflict) in newly_rejected {
            if rejected.insert(index) {
                warnings.push(conflict_warning(
                    vec![
                        entries[index].command_id.clone(),
                        command_id_for_action(&conflict.right.action),
                    ],
                    &conflict,
                    KeymapConflictReason::UserConflictsWithBuiltIn,
                ));
            }
        }
    }
}

fn accepted_user_bindings(
    entries: &[UserBindingEntry],
    rejected: &HashSet<usize>,
) -> (Vec<CustomBinding>, Vec<ReplacedAction>) {
    let mut bindings = Vec::new();
    let mut replaced_actions = Vec::new();
    for (index, entry) in entries.iter().enumerate() {
        if rejected.contains(&index) {
            continue;
        }
        for binding in &entry.bindings {
            replaced_actions.push(ReplacedAction {
                action: binding.action.clone(),
                condition: binding.condition,
            });
            bindings.push(binding.clone());
        }
    }
    (bindings, replaced_actions)
}

fn validate_builtin_bindings(bindings: &[CustomBinding]) {
    for (left_index, left) in bindings.iter().enumerate() {
        for right in bindings.iter().skip(left_index + 1) {
            if left.action != right.action
                && let Some(conflict) = binding_conflict(left, right)
            {
                panic!(
                    "built-in keymap conflict: {} and {} ({:?}, {})",
                    command_id_for_action(&conflict.left.action),
                    command_id_for_action(&conflict.right.action),
                    conflict.relationship,
                    overlapping_context(conflict.left.condition, conflict.right.condition),
                );
            }
        }
    }
}

fn entry_conflict(left: &UserBindingEntry, right: &UserBindingEntry) -> Option<BindingConflict> {
    bindings_conflict_pair(&left.bindings, &right.bindings, false)
}

fn bindings_conflict_pair(
    left: &[CustomBinding],
    right: &[CustomBinding],
    same_collection: bool,
) -> Option<BindingConflict> {
    for (left_index, left_binding) in left.iter().enumerate() {
        for (right_index, right_binding) in right.iter().enumerate() {
            if same_collection && left_index >= right_index {
                continue;
            }
            if let Some(conflict) = binding_conflict(left_binding, right_binding) {
                return Some(conflict);
            }
        }
    }
    None
}

fn binding_conflict(left: &CustomBinding, right: &CustomBinding) -> Option<BindingConflict> {
    let contexts_overlap = match (&left.built_in_identity, &right.built_in_identity) {
        (Some(left), Some(right)) => {
            standard_applicabilities_overlap(&left.applicability, &right.applicability)
        }
        (Some(built_in), None) => {
            standard_applicability_overlaps_condition(&built_in.applicability, right.condition)
        }
        (None, Some(built_in)) => {
            standard_applicability_overlaps_condition(&built_in.applicability, left.condition)
        }
        (None, None) => conditions_overlap(left.condition, right.condition),
    };
    if !contexts_overlap {
        return None;
    }
    let relationship = if left.sequence == right.sequence {
        KeymapConflictRelationship::Identical
    } else if left.sequence.starts_with(&right.sequence)
        || right.sequence.starts_with(&left.sequence)
    {
        KeymapConflictRelationship::StrictPrefix
    } else {
        return None;
    };
    Some(BindingConflict {
        left: left.clone(),
        right: right.clone(),
        relationship,
    })
}

fn conflict_warning(
    mut command_ids: Vec<String>,
    conflict: &BindingConflict,
    reason: KeymapConflictReason,
) -> KeymapStartupWarning {
    command_ids.sort();
    command_ids.dedup();
    KeymapStartupWarning::ConflictingCommandEntry {
        command_ids,
        normalized_sequence: normalized_sequence(&conflict.left, &conflict.right),
        relationship: conflict.relationship,
        overlapping_context: overlapping_context(conflict.left.condition, conflict.right.condition),
        reason,
    }
}

fn normalized_sequence(left: &CustomBinding, right: &CustomBinding) -> String {
    let sequence = if left.sequence.len() <= right.sequence.len() {
        &left.sequence
    } else {
        &right.sequence
    };
    sequence
        .iter()
        .map(format_key_for_keymap)
        .collect::<Vec<_>>()
        .join(" ")
}

fn command_id_for_action(action: &KeyAction) -> String {
    match action {
        KeyAction::Command(command) => command_registry_entry_for_command(command)
            .map(|entry| entry.id.to_owned())
            .unwrap_or_else(|| format!("built-in:{command:?}")),
        KeyAction::OpenQuickOpen => command_registry_entry_for_app_action(AppAction::OpenQuickOpen)
            .map(|entry| entry.id.to_owned())
            .unwrap_or_else(|| "built-in:open_quick_open".to_owned()),
        KeyAction::OpenWorkspaceSwitcher => {
            command_registry_entry_for_app_action(AppAction::OpenWorkspaceSwitcher)
                .map(|entry| entry.id.to_owned())
                .unwrap_or_else(|| "built-in:open_workspace_switcher".to_owned())
        }
        KeyAction::OpenTemplatePicker => {
            command_registry_entry_for_app_action(AppAction::OpenTemplatePicker)
                .map(|entry| entry.id.to_owned())
                .unwrap_or_else(|| "built-in:insert_template".to_owned())
        }
        KeyAction::OpenCommandList => command_registry_entry_for_app_action(AppAction::OpenHelp)
            .map(|entry| entry.id.to_owned())
            .unwrap_or_else(|| "built-in:open_help".to_owned()),
        KeyAction::Quit => command_registry_entry_for_app_action(AppAction::Quit)
            .map(|entry| entry.id.to_owned())
            .unwrap_or_else(|| "built-in:quit".to_owned()),
        KeyAction::None => "built-in:none".to_owned(),
    }
}

fn overlapping_context(left: BindingCondition, right: BindingCondition) -> String {
    format!(
        "mode={}; view={}; selection={}; has_link={}; page_kind={}; table_editor={}",
        overlap_label(left.mode, right.mode),
        overlap_label(left.view, right.view),
        overlap_label(left.selection, right.selection),
        overlap_label(left.has_link, right.has_link),
        overlap_label(left.page_kind, right.page_kind),
        overlap_label(left.table_editor, right.table_editor),
    )
}

fn overlap_label<T: std::fmt::Debug + PartialEq + Copy>(left: T, right: T) -> String {
    if left == right {
        format!("{left:?}").to_ascii_lowercase()
    } else if format!("{left:?}") == "Any" {
        format!("{right:?}").to_ascii_lowercase()
    } else {
        format!("{left:?}").to_ascii_lowercase()
    }
}

fn is_default_suppressed(
    binding: &CustomBinding,
    disabled_actions: &[DisabledAction],
    replaced_actions: &[ReplacedAction],
) -> bool {
    disabled_actions.iter().any(|disabled| {
        disabled.action == binding.action
            && conditions_overlap(disabled.condition, binding.condition)
    }) || replaced_actions.iter().any(|replaced| {
        replaced.action == binding.action
            && conditions_overlap(replaced.condition, binding.condition)
    })
}

fn conditions_overlap(left: BindingCondition, right: BindingCondition) -> bool {
    modes_overlap(left.mode, right.mode)
        && views_overlap(left.view, right.view)
        && selections_overlap(left.selection, right.selection)
        && page_kinds_overlap(left.page_kind, right.page_kind)
        && link_conditions_overlap(left.has_link, right.has_link)
        && table_editor_conditions_overlap(left.table_editor, right.table_editor)
}

fn modes_overlap(left: KeymapMode, right: KeymapMode) -> bool {
    left == KeymapMode::Any || right == KeymapMode::Any || left == right
}

fn views_overlap(left: KeymapView, right: KeymapView) -> bool {
    left == KeymapView::Any || right == KeymapView::Any || left == right
}

fn selections_overlap(left: SelectionCondition, right: SelectionCondition) -> bool {
    left == SelectionCondition::Any || right == SelectionCondition::Any || left == right
}

fn page_kinds_overlap(
    left: crate::ui::keymap_config::PageKind,
    right: crate::ui::keymap_config::PageKind,
) -> bool {
    left == crate::ui::keymap_config::PageKind::Any
        || right == crate::ui::keymap_config::PageKind::Any
        || left == right
}

fn link_conditions_overlap(
    left: crate::ui::keymap_config::LinkCondition,
    right: crate::ui::keymap_config::LinkCondition,
) -> bool {
    left == crate::ui::keymap_config::LinkCondition::Any
        || right == crate::ui::keymap_config::LinkCondition::Any
        || left == right
}

fn table_editor_conditions_overlap(
    left: TableEditorCondition,
    right: TableEditorCondition,
) -> bool {
    left == TableEditorCondition::Any || right == TableEditorCondition::Any || left == right
}

pub(crate) fn key_action_from_spec(spec: KeyActionSpec) -> KeyAction {
    match spec {
        KeyActionSpec::Command(command) => KeyAction::Command(command),
        KeyActionSpec::App(app) => match app {
            AppAction::OpenQuickOpen => KeyAction::OpenQuickOpen,
            AppAction::OpenWorkspaceSwitcher => KeyAction::OpenWorkspaceSwitcher,
            AppAction::OpenTemplatePicker => KeyAction::OpenTemplatePicker,
            AppAction::OpenHelp => KeyAction::OpenCommandList,
            AppAction::Quit => KeyAction::Quit,
        },
        KeyActionSpec::None => KeyAction::None,
    }
}

fn matches_user_condition(condition: BindingCondition, context: &KeymapContext<'_>) -> bool {
    matches_mode(condition.mode, &context.mode)
        && matches_view(condition.view, context.view_mode)
        && matches_selection(condition.selection, context.mode.selected_block().is_some())
        && matches_page_kind(condition.page_kind, context.view_mode)
        && matches_link_condition(condition.has_link, context.has_link)
        && matches_table_editor_condition(condition.table_editor, context.in_table_editor)
}

#[derive(Clone, Copy)]
enum StandardState {
    EditNone,
    EditCharacter,
    SelectNone,
    SelectSingle,
    SelectMulti,
    Visual,
}

#[derive(Clone, Copy)]
enum StandardView {
    SingleNormal,
    SingleJournal,
    Journal,
    TasksOverview,
    BlockExcerpt,
    OtherVirtual,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum StandardOwner {
    Ordinary,
    TableNavigation,
    ViewSearch,
    DeleteConfirmation,
}

fn standard_applicabilities_overlap(
    left: &[StandardBindingApplicability],
    right: &[StandardBindingApplicability],
) -> bool {
    const STATES: [StandardState; 5] = [
        StandardState::EditNone,
        StandardState::EditCharacter,
        StandardState::SelectNone,
        StandardState::SelectSingle,
        StandardState::SelectMulti,
    ];
    const VIEWS: [StandardView; 6] = [
        StandardView::SingleNormal,
        StandardView::SingleJournal,
        StandardView::Journal,
        StandardView::TasksOverview,
        StandardView::BlockExcerpt,
        StandardView::OtherVirtual,
    ];
    if standard_owner(left) != standard_owner(right) {
        return false;
    }
    STATES.into_iter().any(|state| {
        VIEWS.into_iter().any(|view| {
            [false, true].into_iter().any(|fenced| {
                abstract_standard_matches(left, state, view, fenced)
                    && abstract_standard_matches(right, state, view, fenced)
            })
        })
    })
}

fn standard_applicability_overlaps_condition(
    applicability: &[StandardBindingApplicability],
    condition: BindingCondition,
) -> bool {
    const STATES: [StandardState; 6] = [
        StandardState::EditNone,
        StandardState::EditCharacter,
        StandardState::SelectNone,
        StandardState::SelectSingle,
        StandardState::SelectMulti,
        StandardState::Visual,
    ];
    const VIEWS: [StandardView; 6] = [
        StandardView::SingleNormal,
        StandardView::SingleJournal,
        StandardView::Journal,
        StandardView::TasksOverview,
        StandardView::BlockExcerpt,
        StandardView::OtherVirtual,
    ];
    STATES.into_iter().any(|state| {
        VIEWS.into_iter().any(|view| {
            [false, true].into_iter().any(|fenced| {
                [false, true].into_iter().any(|has_link| {
                    [false, true].into_iter().any(|table_editor_active| {
                        abstract_standard_matches(applicability, state, view, fenced)
                            && abstract_standard_table_context_matches(
                                applicability,
                                table_editor_active,
                            )
                            && abstract_user_condition_matches(
                                condition,
                                state,
                                view,
                                has_link,
                                table_editor_active,
                            )
                    })
                })
            })
        })
    })
}

fn standard_owner(applicability: &[StandardBindingApplicability]) -> StandardOwner {
    use StandardBindingApplicability as A;
    if applicability.contains(&A::DialogDeleteConfirmation) {
        StandardOwner::DeleteConfirmation
    } else if applicability.contains(&A::InputOwnerViewSearch) {
        StandardOwner::ViewSearch
    } else if applicability.contains(&A::TableEditorActiveNavigation) {
        StandardOwner::TableNavigation
    } else {
        StandardOwner::Ordinary
    }
}

fn abstract_standard_matches(
    applicability: &[StandardBindingApplicability],
    state: StandardState,
    view: StandardView,
    fenced: bool,
) -> bool {
    use StandardBindingApplicability as A;
    let is_edit = matches!(
        state,
        StandardState::EditNone | StandardState::EditCharacter
    );
    let is_select = matches!(
        state,
        StandardState::SelectNone | StandardState::SelectSingle | StandardState::SelectMulti
    );
    if (applicability.contains(&A::ModeEdit) || applicability.contains(&A::ModeSelect))
        && !((applicability.contains(&A::ModeEdit) && is_edit)
            || (applicability.contains(&A::ModeSelect) && is_select))
    {
        return false;
    }
    let selection_none = matches!(state, StandardState::EditNone | StandardState::SelectNone);
    let selection_character = matches!(state, StandardState::EditCharacter);
    let selection_single = matches!(state, StandardState::EditNone | StandardState::SelectSingle);
    if (applicability.contains(&A::SelectionNone)
        || applicability.contains(&A::SelectionCharacter)
        || applicability.contains(&A::SelectionSingle))
        && !((applicability.contains(&A::SelectionNone) && selection_none)
            || (applicability.contains(&A::SelectionCharacter) && selection_character)
            || (applicability.contains(&A::SelectionSingle) && selection_single))
    {
        return false;
    }
    if applicability.contains(&A::RequiresCharacterSelection) && !selection_character {
        return false;
    }
    if applicability.contains(&A::RequiresMultiBlockSelection)
        && !matches!(state, StandardState::SelectMulti)
    {
        return false;
    }
    if applicability.contains(&A::RequiresFencedCodeBlock) && !fenced {
        return false;
    }
    let has_view = applicability.iter().any(|value| {
        matches!(
            value,
            A::ViewSingle
                | A::ViewBlockExcerpt
                | A::ViewJournal
                | A::ViewNotJournal
                | A::ViewTasksOverview
        )
    });
    let view_matches = (applicability.contains(&A::ViewSingle)
        && matches!(
            view,
            StandardView::SingleNormal | StandardView::SingleJournal
        ))
        || (applicability.contains(&A::ViewBlockExcerpt)
            && matches!(view, StandardView::BlockExcerpt))
        || (applicability.contains(&A::ViewJournal) && matches!(view, StandardView::Journal))
        || (applicability.contains(&A::ViewNotJournal) && !matches!(view, StandardView::Journal))
        || (applicability.contains(&A::ViewTasksOverview)
            && matches!(view, StandardView::TasksOverview));
    if has_view && !view_matches {
        return false;
    }

    let has_page_kind =
        applicability.contains(&A::PageKindNormal) || applicability.contains(&A::PageKindJournal);
    let page_kind_matches = (applicability.contains(&A::PageKindNormal)
        && matches!(view, StandardView::SingleNormal))
        || (applicability.contains(&A::PageKindJournal)
            && matches!(view, StandardView::SingleJournal | StandardView::Journal));
    !has_page_kind || page_kind_matches
}

fn abstract_standard_table_context_matches(
    applicability: &[StandardBindingApplicability],
    table_editor_active: bool,
) -> bool {
    use StandardBindingApplicability as A;
    let owner_matches = match standard_owner(applicability) {
        StandardOwner::Ordinary => !table_editor_active,
        StandardOwner::TableNavigation => table_editor_active,
        StandardOwner::ViewSearch | StandardOwner::DeleteConfirmation => true,
    };
    owner_matches && !(applicability.contains(&A::TableEditorInactive) && table_editor_active)
}

fn abstract_user_condition_matches(
    condition: BindingCondition,
    state: StandardState,
    view: StandardView,
    has_link: bool,
    table_editor_active: bool,
) -> bool {
    let mode_matches = match condition.mode {
        KeymapMode::Any => true,
        KeymapMode::Edit => matches!(
            state,
            StandardState::EditNone | StandardState::EditCharacter
        ),
        KeymapMode::Select => matches!(
            state,
            StandardState::SelectNone | StandardState::SelectSingle | StandardState::SelectMulti
        ),
        KeymapMode::Visual => matches!(state, StandardState::Visual),
    };
    let has_selection = matches!(
        state,
        StandardState::SelectSingle | StandardState::SelectMulti
    );
    let selection_matches = match condition.selection {
        SelectionCondition::Any => true,
        SelectionCondition::None => !has_selection,
        SelectionCondition::Some => has_selection,
    };
    let view_matches = match condition.view {
        KeymapView::Any => true,
        KeymapView::Single => matches!(
            view,
            StandardView::SingleNormal | StandardView::SingleJournal
        ),
        KeymapView::Journal => matches!(view, StandardView::Journal),
        KeymapView::TasksOverview => matches!(view, StandardView::TasksOverview),
    };
    let page_kind_matches = match condition.page_kind {
        PageKind::Any => true,
        PageKind::Normal => matches!(view, StandardView::SingleNormal),
        PageKind::Journal => matches!(view, StandardView::SingleJournal | StandardView::Journal),
        PageKind::Virtual => matches!(
            view,
            StandardView::TasksOverview | StandardView::OtherVirtual
        ),
    };
    mode_matches
        && selection_matches
        && view_matches
        && page_kind_matches
        && matches_link_condition(condition.has_link, has_link)
        && matches_table_editor_condition(condition.table_editor, table_editor_active)
}

fn matches_standard_applicability(
    applicability: &[StandardBindingApplicability],
    context: &KeymapContext<'_>,
) -> bool {
    use StandardBindingApplicability as A;

    let owner_matches = if applicability.contains(&A::DialogDeleteConfirmation) {
        context.dialog == KeymapDialog::DeleteConfirmation
    } else if applicability.contains(&A::InputOwnerViewSearch) {
        context.dialog == KeymapDialog::None && context.input_owner == KeymapInputOwner::ViewSearch
    } else if applicability.contains(&A::TableEditorActiveNavigation) {
        context.dialog == KeymapDialog::None
            && context.input_owner == KeymapInputOwner::Ordinary
            && context.in_table_editor
            && !context.table_editor_editing
    } else {
        context.dialog == KeymapDialog::None
            && context.input_owner == KeymapInputOwner::Ordinary
            && !context.in_table_editor
    };
    if !owner_matches {
        return false;
    }

    let modes = [A::ModeEdit, A::ModeSelect];
    if applicability.iter().any(|value| modes.contains(value))
        && !((applicability.contains(&A::ModeEdit)
            && matches!(context.mode, EditorMode::Edit { .. }))
            || (applicability.contains(&A::ModeSelect)
                && matches!(context.mode, EditorMode::Select { .. })))
    {
        return false;
    }

    let views = [
        A::ViewSingle,
        A::ViewBlockExcerpt,
        A::ViewJournal,
        A::ViewNotJournal,
        A::ViewTasksOverview,
    ];
    if applicability.iter().any(|value| views.contains(value))
        && !((applicability.contains(&A::ViewSingle)
            && matches!(context.view_mode, ViewMode::SinglePage(_)))
            || (applicability.contains(&A::ViewBlockExcerpt)
                && matches!(context.view_mode, ViewMode::BlockExcerpt { .. }))
            || (applicability.contains(&A::ViewJournal)
                && matches!(context.view_mode, ViewMode::JournalStream { .. }))
            || (applicability.contains(&A::ViewNotJournal)
                && !matches!(context.view_mode, ViewMode::JournalStream { .. }))
            || (applicability.contains(&A::ViewTasksOverview)
                && matches!(context.view_mode, ViewMode::TasksOverview { .. })))
    {
        return false;
    }

    let selection_none = match &context.mode {
        EditorMode::Edit { char_selection, .. } => char_selection.is_none(),
        EditorMode::Select { selected_block, .. } => selected_block.is_none(),
        EditorMode::Visual { .. } => false,
    };
    let selection_character = context.mode.has_char_selection();
    let selection_single = match &context.mode {
        EditorMode::Edit { char_selection, .. } => char_selection.is_none(),
        EditorMode::Select {
            selected_block,
            multi_block_selection,
            ..
        } => selected_block.is_some() && multi_block_selection.is_none(),
        EditorMode::Visual { .. } => false,
    };
    let selections = [A::SelectionNone, A::SelectionCharacter, A::SelectionSingle];
    if applicability.iter().any(|value| selections.contains(value))
        && !((applicability.contains(&A::SelectionNone) && selection_none)
            || (applicability.contains(&A::SelectionCharacter) && selection_character)
            || (applicability.contains(&A::SelectionSingle) && selection_single))
    {
        return false;
    }

    if applicability.contains(&A::RequiresCharacterSelection) && !selection_character {
        return false;
    }
    if applicability.contains(&A::RequiresMultiBlockSelection)
        && !context.mode.has_multi_block_selection()
    {
        return false;
    }
    if applicability.contains(&A::RequiresFencedCodeBlock) && !context.active_block_is_fenced {
        return false;
    }
    if applicability.contains(&A::TableEditorInactive) && context.in_table_editor {
        return false;
    }

    let page_kind_matches = (applicability.contains(&A::PageKindNormal)
        && matches!(context.view_mode, ViewMode::SinglePage(key) if !key.is_journal()))
        || (applicability.contains(&A::PageKindJournal)
            && (matches!(context.view_mode, ViewMode::JournalStream { .. })
                || matches!(context.view_mode, ViewMode::SinglePage(key) if key.is_journal())));
    !((applicability.contains(&A::PageKindNormal) || applicability.contains(&A::PageKindJournal))
        && !page_kind_matches)
}

fn matches_mode(condition: KeymapMode, mode: &EditorMode) -> bool {
    match condition {
        KeymapMode::Any => true,
        KeymapMode::Edit => matches!(mode, EditorMode::Edit { .. }),
        KeymapMode::Select => matches!(mode, EditorMode::Select { .. }),
        KeymapMode::Visual => matches!(mode, EditorMode::Visual { .. }),
    }
}

fn matches_view(condition: KeymapView, view_mode: &ViewMode) -> bool {
    match condition {
        KeymapView::Any => true,
        KeymapView::Single => matches!(view_mode, ViewMode::SinglePage(_)),
        KeymapView::Journal => matches!(view_mode, ViewMode::JournalStream { .. }),
        KeymapView::TasksOverview => matches!(view_mode, ViewMode::TasksOverview { .. }),
    }
}

fn matches_selection(condition: SelectionCondition, has_selection: bool) -> bool {
    match condition {
        SelectionCondition::Any => true,
        SelectionCondition::None => !has_selection,
        SelectionCondition::Some => has_selection,
    }
}

fn matches_link_condition(condition: LinkCondition, has_link: bool) -> bool {
    match condition {
        LinkCondition::Any => true,
        LinkCondition::Present => has_link,
        LinkCondition::Absent => !has_link,
    }
}

fn matches_page_kind(condition: PageKind, view_mode: &ViewMode) -> bool {
    match condition {
        PageKind::Any => true,
        PageKind::Normal => {
            matches!(view_mode, ViewMode::SinglePage(page_key) if !page_key.is_journal())
        }
        PageKind::Journal => {
            matches!(view_mode, ViewMode::JournalStream { .. })
                || matches!(view_mode, ViewMode::SinglePage(page_key) if page_key.is_journal())
        }
        PageKind::Virtual => matches!(
            view_mode,
            ViewMode::TasksOverview { .. }
                | ViewMode::NamespaceTarget { .. }
                | ViewMode::TagTarget { .. }
                | ViewMode::PropertyKeyTarget { .. }
                | ViewMode::PropertyValueTarget { .. }
        ),
    }
}

fn matches_table_editor_condition(condition: TableEditorCondition, in_table_editor: bool) -> bool {
    match condition {
        TableEditorCondition::Any => true,
        TableEditorCondition::Active => in_table_editor,
        TableEditorCondition::Inactive => !in_table_editor,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::input::{NormalizedKeyCode, NormalizedModifiers};

    fn key(character: char) -> NormalizedKey {
        NormalizedKey::new(
            NormalizedKeyCode::Char(character),
            NormalizedModifiers::none(),
        )
    }

    fn condition() -> BindingCondition {
        BindingCondition {
            mode: KeymapMode::Any,
            view: KeymapView::Any,
            selection: SelectionCondition::Any,
            has_link: LinkCondition::Any,
            page_kind: PageKind::Any,
            table_editor: TableEditorCondition::Any,
        }
    }

    fn binding(
        sequence: Vec<NormalizedKey>,
        action: KeyAction,
        condition: BindingCondition,
    ) -> CustomBinding {
        CustomBinding {
            sequence,
            action,
            condition,
            label: None,
            built_in_identity: None,
        }
    }

    fn entry(id: &str, sequence: Vec<NormalizedKey>, action: KeyAction) -> UserBindingEntry {
        UserBindingEntry {
            command_id: id.to_string(),
            bindings: vec![binding(sequence, action, condition())],
        }
    }

    #[test]
    fn pck5_connected_identical_and_prefix_conflict_sets_reject_every_member() {
        let entries = vec![
            entry("one", vec![key('g')], KeyAction::OpenQuickOpen),
            entry("two", vec![key('g'), key('x')], KeyAction::OpenCommandList),
            entry("three", vec![key('g'), key('x'), key('y')], KeyAction::Quit),
        ];
        let mut warnings = Vec::new();

        let rejected = reject_conflicting_user_entries(&entries, &mut warnings);

        assert_eq!(rejected.len(), 3);
        assert!(warnings.iter().all(|warning| matches!(
            warning,
            KeymapStartupWarning::ConflictingCommandEntry { command_ids, .. }
            if command_ids == &vec!["one".to_string(), "three".to_string(), "two".to_string()]
        )));
    }

    #[test]
    fn pck5_conflict_rejection_is_declaration_order_independent() {
        let entries = vec![
            entry("one", vec![key('g')], KeyAction::OpenQuickOpen),
            entry("two", vec![key('g'), key('x')], KeyAction::OpenCommandList),
            entry("valid", vec![key('z')], KeyAction::Quit),
        ];
        let mut forward_warnings = Vec::new();
        let forward = reject_conflicting_user_entries(&entries, &mut forward_warnings);
        let mut reversed = entries.clone();
        reversed.reverse();
        let mut reverse_warnings = Vec::new();
        let reverse = reject_conflicting_user_entries(&reversed, &mut reverse_warnings);

        let rejected_ids = |entries: &[UserBindingEntry], rejected: HashSet<usize>| {
            let mut ids = rejected
                .into_iter()
                .map(|index| entries[index].command_id.clone())
                .collect::<Vec<_>>();
            ids.sort();
            ids
        };
        assert_eq!(
            rejected_ids(&reversed, reverse),
            rejected_ids(&entries, forward)
        );
    }

    #[test]
    fn pck5_all_context_dimensions_require_overlap_and_disjoint_contexts_reuse_keys() {
        let base = condition();
        let pairs = [
            (
                BindingCondition {
                    mode: KeymapMode::Edit,
                    ..base
                },
                BindingCondition {
                    mode: KeymapMode::Select,
                    ..base
                },
            ),
            (
                BindingCondition {
                    view: KeymapView::Single,
                    ..base
                },
                BindingCondition {
                    view: KeymapView::Journal,
                    ..base
                },
            ),
            (
                BindingCondition {
                    selection: SelectionCondition::None,
                    ..base
                },
                BindingCondition {
                    selection: SelectionCondition::Some,
                    ..base
                },
            ),
            (
                BindingCondition {
                    has_link: LinkCondition::Present,
                    ..base
                },
                BindingCondition {
                    has_link: LinkCondition::Absent,
                    ..base
                },
            ),
            (
                BindingCondition {
                    page_kind: PageKind::Normal,
                    ..base
                },
                BindingCondition {
                    page_kind: PageKind::Virtual,
                    ..base
                },
            ),
            (
                BindingCondition {
                    table_editor: TableEditorCondition::Active,
                    ..base
                },
                BindingCondition {
                    table_editor: TableEditorCondition::Inactive,
                    ..base
                },
            ),
        ];
        for (left, right) in pairs {
            assert!(
                binding_conflict(
                    &binding(vec![key('g')], KeyAction::OpenQuickOpen, left),
                    &binding(vec![key('g')], KeyAction::OpenCommandList, right),
                )
                .is_none()
            );
        }
        assert!(
            binding_conflict(
                &binding(vec![key('g')], KeyAction::OpenQuickOpen, base),
                &binding(vec![key('g')], KeyAction::OpenCommandList, base),
            )
            .is_some()
        );
    }

    #[test]
    fn pck5_rejected_entries_restore_defaults_or_remain_unbound_and_preserve_unrelated_entries() {
        let entries = vec![
            entry("conflicting", vec![key('x')], KeyAction::OpenQuickOpen),
            entry("unrelated", vec![key('z')], KeyAction::Quit),
        ];
        let defaults = vec![binding(
            vec![key('x')],
            KeyAction::OpenCommandList,
            condition(),
        )];
        let mut warnings = Vec::new();
        let (bindings, replacements) = resolve_effective_user_bindings(
            &entries,
            &HashSet::new(),
            &defaults,
            &[],
            &mut warnings,
        );

        assert_eq!(bindings.len(), 1);
        assert_eq!(bindings[0].action, KeyAction::Quit);
        assert_eq!(replacements.len(), 1);
        assert!(matches!(
            warnings[0],
            KeymapStartupWarning::ConflictingCommandEntry {
                reason: KeymapConflictReason::UserConflictsWithBuiltIn,
                ..
            }
        ));

        let (unbound, _) = resolve_effective_user_bindings(
            &entries[..1],
            &HashSet::new(),
            &[],
            &[],
            &mut Vec::new(),
        );
        assert_eq!(
            unbound.len(),
            1,
            "disable_defaults keeps a valid user entry active"
        );
    }

    #[test]
    fn pck5_builtin_internal_conflicts_fail_deterministically() {
        let bindings = vec![
            binding(vec![key('g')], KeyAction::OpenQuickOpen, condition()),
            binding(vec![key('g')], KeyAction::OpenCommandList, condition()),
        ];
        let result = std::panic::catch_unwind(|| validate_builtin_bindings(&bindings));
        assert!(result.is_err());
    }

    #[test]
    fn pck5_warning_payload_identifies_sequences_context_and_reason() {
        let left = binding(vec![key('g')], KeyAction::OpenQuickOpen, condition());
        let right = binding(
            vec![key('g'), key('x')],
            KeyAction::OpenCommandList,
            condition(),
        );
        let warning = conflict_warning(
            vec!["open_help".to_string(), "open_quick_open".to_string()],
            &binding_conflict(&left, &right).unwrap(),
            KeymapConflictReason::UserConflictSet,
        );

        assert!(
            matches!(warning, KeymapStartupWarning::ConflictingCommandEntry {
            command_ids,
            normalized_sequence,
            relationship: KeymapConflictRelationship::StrictPrefix,
            overlapping_context,
            reason: KeymapConflictReason::UserConflictSet,
        } if command_ids.len() == 2 && normalized_sequence == "g" && overlapping_context.contains("mode=any"))
        );
    }
}
