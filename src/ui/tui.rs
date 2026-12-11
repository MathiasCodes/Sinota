// Public API for future features
#![allow(dead_code)]

// TUI module
//
// Responsibilities:
// - Terminal event loop (crossterm)
// - Key event normalization
// - Keymap mapping (Arrow-First default)
// - Call command executor
// - Draw via ratatui
//
// Primary specs:
// - spec/50-command-model.md
// - spec/40-rendering-pipeline.md

use crate::core::commands::{Command, EditorMode};
use crate::core::view_mode::ViewMode;
use crate::ui::input::NormalizedKey;
use crate::ui::keymap_config::{KeymapConfig, KeymapStartupWarning};
use crate::ui::which_key::EffectivePendingSnapshot;
use crossterm::event::KeyEvent;

#[path = "tui/custom_keymap.rs"]
mod custom_keymap;
#[path = "tui/default_bindings.rs"]
mod default_bindings;
#[path = "tui/labels.rs"]
mod labels;
#[path = "tui/runtime.rs"]
mod runtime;

pub use crate::ui::tui::labels::action_label_long;

pub(crate) fn action_label(action: &KeyAction) -> String {
    labels::action_label(action)
}

pub(crate) fn key_action_from_registry_spec(
    spec: crate::ui::keymap_config::KeyActionSpec,
) -> KeyAction {
    custom_keymap::key_action_from_spec(spec)
}
use custom_keymap::{CustomKeymap, CustomMapResult};

/// Application-level action that can result from key input
///
/// This separates application control (like Quit) from document commands.
#[derive(Debug, Clone, PartialEq)]
pub enum KeyAction {
    /// Execute a document command
    Command(Command),
    /// Open or toggle the quick-open overlay
    OpenQuickOpen,
    /// Open the workspace switcher dialog
    OpenWorkspaceSwitcher,
    OpenTemplatePicker,
    /// Open or toggle the command list dialog
    OpenCommandList,
    /// Quit the application
    Quit,
    /// No action for this key
    None,
}

/// Display-friendly binding information derived from the keymap.
#[derive(Debug, Clone, PartialEq)]
pub struct KeymapBindingDisplay {
    pub label: String,
    pub keys: String,
    pub action: KeyAction,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KeymapInputOwner {
    Ordinary,
    ViewSearch,
}

#[cfg(test)]
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ConsumerVisibleBuiltInBinding {
    pub(crate) command_id: &'static str,
    pub(crate) sequence_ordinal: usize,
    pub(crate) sequence: Vec<NormalizedKey>,
    pub(crate) action: KeyAction,
    pub(crate) applicability: Vec<crate::ui::keymap_config::StandardBindingApplicability>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KeymapDialog {
    None,
    DeleteConfirmation,
    MovePageToWorkspace,
}

#[derive(Debug, Clone)]
pub(crate) struct KeymapContext<'a> {
    pub(crate) mode: EditorMode,
    pub(crate) view_mode: &'a ViewMode,
    pub(crate) has_link: bool,
    pub(crate) in_table_editor: bool,
    pub(crate) table_editor_editing: bool,
    pub(crate) active_block_is_fenced: bool,
    pub(crate) input_owner: KeymapInputOwner,
    pub(crate) dialog: KeymapDialog,
}

impl<'a> KeymapContext<'a> {
    pub(crate) fn ordinary(mode: &'a EditorMode, view_mode: &'a ViewMode) -> Self {
        Self {
            mode: mode.clone(),
            view_mode,
            has_link: false,
            in_table_editor: false,
            table_editor_editing: false,
            active_block_is_fenced: false,
            input_owner: KeymapInputOwner::Ordinary,
            dialog: KeymapDialog::None,
        }
    }

    pub(crate) fn from_executor(
        executor: &'a crate::core::commands::CommandExecutor,
        has_link: bool,
        in_table_editor: bool,
        table_editor_editing: bool,
    ) -> Self {
        let active_block_id = match executor.editor_mode() {
            EditorMode::Edit { cursor, .. } => Some(cursor.block_id),
            EditorMode::Select {
                selected_block: Some(block_id),
                multi_block_selection: None,
                ..
            } => Some(block_id),
            _ => None,
        };
        let active_block_is_fenced = active_block_id
            .and_then(|block_id| executor.document.get_block(&block_id))
            .is_some_and(|block| {
                !crate::core::code_block::code_occurrences(&block.text.to_string()).is_empty()
            });
        Self {
            mode: executor.editor_mode(),
            view_mode: &executor.view_mode,
            has_link,
            in_table_editor,
            table_editor_editing,
            active_block_is_fenced,
            input_owner: KeymapInputOwner::Ordinary,
            dialog: KeymapDialog::None,
        }
    }
}

/// Keymap for translating key events to commands
///
/// Implements the Arrow-First keymap as specified in spec/50-command-model.md section 5.
#[derive(Debug)]
pub struct Keymap {
    custom: CustomKeymap,
    startup_warnings: Vec<KeymapStartupWarning>,
}

impl Keymap {
    /// Create a new keymap with Arrow-First defaults
    pub fn arrow_first() -> Self {
        Self::from_config(&KeymapConfig::default())
    }

    /// Create a keymap from configuration.
    pub fn from_config(config: &KeymapConfig) -> Self {
        let (custom, mut startup_warnings) = CustomKeymap::from_config(config);
        startup_warnings.extend(config.warnings.iter().cloned());
        Keymap {
            custom,
            startup_warnings,
        }
    }

    #[cfg(test)]
    pub(crate) fn from_config_with_test_defaults(
        config: &KeymapConfig,
        defaults: &KeymapConfig,
    ) -> Self {
        let (custom, mut startup_warnings) =
            CustomKeymap::from_config_with_test_defaults(config, defaults);
        startup_warnings.extend(config.warnings.iter().cloned());
        Keymap {
            custom,
            startup_warnings,
        }
    }

    pub fn startup_warnings(&self) -> &[KeymapStartupWarning] {
        &self.startup_warnings
    }

    #[cfg(test)]
    pub(crate) fn consumer_visible_builtin_bindings(&self) -> Vec<ConsumerVisibleBuiltInBinding> {
        self.custom.consumer_visible_builtin_bindings()
    }

    /// Map a normalized key to an action
    ///
    /// This is the primary interface for the event loop.
    /// Returns (KeyAction, should_clear_pending)
    pub fn map(
        &mut self,
        key: &NormalizedKey,
        mode: EditorMode,
        has_selection: bool,
        view_mode: &ViewMode,
    ) -> KeyAction {
        let _ = has_selection;
        let context = KeymapContext::ordinary(&mode, view_mode);
        self.map_with_full_context(key, &context)
    }

    pub fn map_with_link_context(
        &mut self,
        key: &NormalizedKey,
        mode: EditorMode,
        has_selection: bool,
        view_mode: &ViewMode,
        has_link: bool,
    ) -> KeyAction {
        let _ = has_selection;
        let mut context = KeymapContext::ordinary(&mode, view_mode);
        context.has_link = has_link;
        self.map_with_full_context(key, &context)
    }

    pub(crate) fn map_with_full_context(
        &mut self,
        key: &NormalizedKey,
        context: &KeymapContext<'_>,
    ) -> KeyAction {
        if self.has_pending()
            && matches!(key.code, crate::ui::input::NormalizedKeyCode::Escape)
            && !key.modifiers.ctrl
            && !key.modifiers.alt
        {
            self.clear_pending();
            return KeyAction::None;
        }
        match self.custom.map(key, context) {
            CustomMapResult::Consumed(action) => action,
            CustomMapResult::PendingMiss => KeyAction::None,
            CustomMapResult::NoMatch => runtime::unmatched_key_action(key, context),
        }
    }

    /// Map only a direct binding without creating or continuing pending state.
    /// Focused input owners use this for their own direct actions.
    pub(crate) fn map_direct_with_full_context(
        &self,
        key: &NormalizedKey,
        context: &KeymapContext<'_>,
    ) -> KeyAction {
        self.custom.map_direct(key, context)
    }

    /// Map a crossterm KeyEvent to an action (convenience method)
    pub fn map_key(
        &mut self,
        key_event: KeyEvent,
        mode: EditorMode,
        has_selection: bool,
        view_mode: &ViewMode,
    ) -> Option<Command> {
        let normalized = NormalizedKey::from_crossterm(key_event);
        match self.map(&normalized, mode, has_selection, view_mode) {
            KeyAction::Command(cmd) => Some(cmd),
            _ => None,
        }
    }

    /// Map a crossterm KeyEvent to a KeyAction (includes Quit)
    pub fn map_key_action(
        &mut self,
        key_event: KeyEvent,
        mode: EditorMode,
        has_selection: bool,
        view_mode: &ViewMode,
    ) -> KeyAction {
        let normalized = NormalizedKey::from_crossterm(key_event);
        self.map(&normalized, mode, has_selection, view_mode)
    }

    /// List available key bindings for the current context, respecting custom overrides.
    pub fn available_bindings(
        &self,
        mode: EditorMode,
        has_selection: bool,
        view_mode: &ViewMode,
    ) -> Vec<KeymapBindingDisplay> {
        let _ = has_selection;
        let context = KeymapContext::ordinary(&mode, view_mode);
        self.available_bindings_with_full_context(&context)
    }

    pub fn available_bindings_with_link_context(
        &self,
        mode: EditorMode,
        has_selection: bool,
        view_mode: &ViewMode,
        has_link: bool,
    ) -> Vec<KeymapBindingDisplay> {
        let _ = has_selection;
        let mut context = KeymapContext::ordinary(&mode, view_mode);
        context.has_link = has_link;
        self.available_bindings_with_full_context(&context)
    }

    pub(crate) fn available_bindings_with_full_context(
        &self,
        context: &KeymapContext<'_>,
    ) -> Vec<KeymapBindingDisplay> {
        runtime::available_bindings(&self.custom, context)
    }

    /// Clear any pending multi-key sequence
    pub fn clear_pending(&mut self) {
        self.custom.clear_pending();
    }

    /// Check if there's a pending multi-key sequence
    pub fn has_pending(&self) -> bool {
        self.custom.has_pending()
    }

    /// Reevaluate matcher-owned pending candidates before a render using the
    /// current context. This only preserves surviving original candidates; it
    /// never executes or adds a sequence after a context transition.
    pub(crate) fn reevaluate_pending_with_full_context(&self, context: &KeymapContext<'_>) {
        self.custom.reevaluate_pending(context);
    }

    /// Return the current custom matcher pending state for read-only Which-Key
    /// presentation. The snapshot is absent for non-matcher pending states.
    pub(crate) fn effective_pending_snapshot(
        &self,
        command_available: &dyn Fn(&str) -> bool,
    ) -> Option<EffectivePendingSnapshot> {
        self.custom.effective_pending_snapshot(command_available)
    }

    /// Get pending key information for status bar display
    ///
    /// Returns information about the current pending key and available follow-up keys.
    /// This is used by the status bar to show available options during multi-key sequences.
    pub fn get_pending_info(
        &self,
        view_mode: &ViewMode,
    ) -> Option<crate::ui::status_bar::PendingKeyInfo> {
        let custom_pending =
            self.custom
                .pending_info()
                .map(|pending| crate::ui::status_bar::PendingKeyInfo {
                    key: pending.display_key,
                    available_keys: aggregate_pending_candidates(pending.available_keys),
                });
        let _ = view_mode;
        custom_pending
    }
}

fn aggregate_pending_candidates(candidates: Vec<(String, String)>) -> Vec<(String, String)> {
    let mut aggregated = Vec::new();
    for candidate in candidates {
        push_pending_candidate(&mut aggregated, candidate);
    }
    aggregated
}

fn push_pending_candidate(aggregated: &mut Vec<(String, String)>, candidate: (String, String)) {
    let (key, label) = candidate;
    if let Some((existing_keys, _)) = aggregated
        .iter_mut()
        .find(|(_, existing_label)| *existing_label == label)
    {
        let mut parts: Vec<String> = existing_keys
            .split(" / ")
            .map(ToString::to_string)
            .collect();
        if !parts.contains(&key) {
            parts.push(key);
            *existing_keys = parts.join(" / ");
        }
    } else {
        aggregated.push((key, label));
    }
}

impl Default for Keymap {
    fn default() -> Self {
        Self::arrow_first()
    }
}

/// TUI application state
#[derive(Debug)]
pub struct TuiApp {
    keymap: Keymap,
}

impl TuiApp {
    /// Create a new TUI application
    pub fn new() -> Self {
        TuiApp {
            keymap: Keymap::arrow_first(),
        }
    }

    /// Get the keymap
    pub fn keymap(&self) -> &Keymap {
        &self.keymap
    }

    /// Get a mutable reference to the keymap
    pub fn keymap_mut(&mut self) -> &mut Keymap {
        &mut self.keymap
    }
}

impl Default for TuiApp {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests;
