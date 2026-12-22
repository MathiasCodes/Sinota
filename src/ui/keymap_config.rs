// Public API for future features
#![allow(dead_code)]

// Keymap configuration loader and parsing.
//
// This module loads a separate keymap.toml file and converts command-centric
// key assignments into a structured format for the TUI keymap.

use crate::core::commands::Command;
use crate::ui::input::{NormalizedKey, NormalizedKeyCode, NormalizedModifiers};
use serde::{Deserialize, Deserializer};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default)]
pub struct KeymapConfig {
    pub keymap: KeymapOptions,
    pub commands: Vec<CommandBindingConfig>,
    pub warnings: Vec<KeymapStartupWarning>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct KeymapOptions {
    #[serde(default)]
    pub disable_defaults: bool,
}

#[derive(Debug, Clone)]
pub struct CommandBindingConfig {
    pub command_id: String,
    pub keys: Vec<String>,
    pub disabled: bool,
    pub when: CommandWhenConfig,
}

#[derive(Debug, Clone, Default)]
pub struct CommandWhenConfig {
    pub mode: Vec<KeymapMode>,
    pub view: Vec<KeymapView>,
    pub selection: Vec<SelectionCondition>,
    pub has_link: LinkCondition,
    pub page_kind: Vec<PageKind>,
    pub table_editor: TableEditorCondition,
}

#[derive(Debug, Clone)]
pub struct KeymapLoadReport {
    pub path: PathBuf,
    pub status: KeymapLoadStatus,
    pub base: &'static str,
    pub warnings: Vec<KeymapStartupWarning>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeymapLoadStatus {
    Loaded,
    Missing,
    ReadError,
    ParseError,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeymapStartupWarning {
    ReadError {
        path: PathBuf,
        error: String,
    },
    ParseError {
        path: PathBuf,
        error: String,
    },
    InvalidCommandEntry {
        command_id: String,
        reason: String,
    },
    ConflictingCommandEntry {
        command_ids: Vec<String>,
        normalized_sequence: String,
        relationship: KeymapConflictRelationship,
        overlapping_context: String,
        reason: KeymapConflictReason,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeymapConflictRelationship {
    Identical,
    StrictPrefix,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeymapConflictReason {
    UserConflictSet,
    UserConflictsWithBuiltIn,
}

impl<'de> Deserialize<'de> for KeymapConfig {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = RawKeymapConfig::deserialize(deserializer)?;
        Ok(Self::from_raw(raw))
    }
}

impl KeymapConfig {
    pub fn load() -> Self {
        Self::load_with_report().0
    }

    pub fn load_with_report() -> (Self, KeymapLoadReport) {
        let path = get_global_keymap_path();
        Self::load_from_path_with_report(&path)
    }

    pub fn load_from_path(path: &Path) -> Self {
        Self::load_from_path_with_report(path).0
    }

    pub fn load_from_path_with_report(path: &Path) -> (Self, KeymapLoadReport) {
        if !path.exists() {
            return (
                Self::default(),
                KeymapLoadReport {
                    path: path.to_path_buf(),
                    status: KeymapLoadStatus::Missing,
                    base: "standard",
                    warnings: Vec::new(),
                },
            );
        }

        let contents = match std::fs::read_to_string(path) {
            Ok(c) => c,
            Err(e) => {
                eprintln!(
                    "Warning: Failed to read keymap file '{}': {}",
                    path.display(),
                    e
                );
                eprintln!("Using standard keymap.");
                return (
                    Self::default(),
                    KeymapLoadReport {
                        path: path.to_path_buf(),
                        status: KeymapLoadStatus::ReadError,
                        base: "standard",
                        warnings: vec![KeymapStartupWarning::ReadError {
                            path: path.to_path_buf(),
                            error: e.to_string(),
                        }],
                    },
                );
            }
        };

        match toml::from_str::<KeymapConfig>(&contents) {
            Ok(config) => {
                let base = if config.keymap.disable_defaults {
                    "none"
                } else {
                    "standard"
                };
                (
                    config,
                    KeymapLoadReport {
                        path: path.to_path_buf(),
                        status: KeymapLoadStatus::Loaded,
                        base,
                        warnings: Vec::new(),
                    },
                )
            }
            Err(e) => {
                eprintln!(
                    "Warning: Failed to parse keymap file '{}': {}",
                    path.display(),
                    e
                );
                eprintln!("Using standard keymap.");
                (
                    Self::default(),
                    KeymapLoadReport {
                        path: path.to_path_buf(),
                        status: KeymapLoadStatus::ParseError,
                        base: "standard",
                        warnings: vec![KeymapStartupWarning::ParseError {
                            path: path.to_path_buf(),
                            error: e.to_string(),
                        }],
                    },
                )
            }
        }
    }

    pub fn resolve_bindings(&self) -> Vec<KeyBindingSpec> {
        let mut resolved = Vec::new();

        for command in &self.commands {
            match KeyBindingSpec::from_command_config(command) {
                Ok(mut specs) => resolved.append(&mut specs),
                Err(err) => {
                    eprintln!(
                        "Warning: Invalid keymap command '{}': {}",
                        command.command_id, err
                    );
                }
            }
        }

        resolved
    }

    pub fn resolve_disabled_actions(&self) -> Vec<DisabledActionSpec> {
        let mut resolved = Vec::new();

        for command in &self.commands {
            if !command.disabled {
                continue;
            }

            match parse_command_id(&command.command_id) {
                Ok(action) => {
                    for condition in expand_conditions(&command.when) {
                        resolved.push(DisabledActionSpec {
                            action: action.clone(),
                            condition,
                        });
                    }
                }
                Err(err) => {
                    eprintln!(
                        "Warning: Invalid keymap command '{}': {}",
                        command.command_id, err
                    );
                }
            }
        }

        resolved
    }

    fn from_raw(raw: RawKeymapConfig) -> Self {
        let mut commands = Vec::new();
        let mut warnings = Vec::new();

        for (command_id, value) in raw.commands {
            match RawCommandBindingConfig::deserialize(value) {
                Ok(entry) => commands.push(CommandBindingConfig {
                    command_id,
                    keys: entry.keys,
                    disabled: entry.disabled,
                    when: CommandWhenConfig::from_raw(entry.when),
                }),
                Err(err) => {
                    eprintln!("Warning: Invalid keymap command '{}': {}", command_id, err);
                    warnings.push(KeymapStartupWarning::InvalidCommandEntry {
                        command_id,
                        reason: err.to_string(),
                    });
                }
            }
        }

        Self {
            keymap: raw.keymap,
            commands,
            warnings,
        }
    }
}

#[derive(Debug, Deserialize, Default)]
struct RawKeymapConfig {
    #[serde(default)]
    keymap: KeymapOptions,
    #[serde(default)]
    commands: toml::value::Table,
}

#[derive(Debug, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct RawCommandBindingConfig {
    keys: Vec<String>,
    disabled: bool,
    when: RawCommandWhenConfig,
}

#[derive(Debug, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct RawCommandWhenConfig {
    mode: Vec<KeymapMode>,
    view: Vec<KeymapView>,
    selection: Vec<SelectionCondition>,
    has_link: Option<bool>,
    page_kind: Vec<PageKind>,
    table_editor: TableEditorCondition,
}

impl CommandWhenConfig {
    fn from_raw(raw: RawCommandWhenConfig) -> Self {
        Self {
            mode: raw.mode,
            view: raw.view,
            selection: raw.selection,
            has_link: match raw.has_link {
                Some(true) => LinkCondition::Present,
                Some(false) => LinkCondition::Absent,
                None => LinkCondition::Any,
            },
            page_kind: raw.page_kind,
            table_editor: raw.table_editor,
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum KeymapMode {
    #[default]
    Any,
    Edit,
    Select,
    Visual,
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum KeymapView {
    #[default]
    Any,
    Single,
    Journal,
    TasksOverview,
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum SelectionCondition {
    #[default]
    Any,
    None,
    Some,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LinkCondition {
    #[default]
    Any,
    Present,
    Absent,
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum PageKind {
    #[default]
    Any,
    Normal,
    Journal,
    Virtual,
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum TableEditorCondition {
    #[default]
    Any,
    Active,
    Inactive,
}

#[derive(Debug, Clone)]
pub enum KeyActionSpec {
    Command(Command),
    App(AppAction),
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppAction {
    OpenQuickOpen,
    OpenWorkspaceSwitcher,
    OpenTemplatePicker,
    OpenHelp,
    Quit,
}

#[derive(Debug, Clone, Copy)]
pub struct BindingCondition {
    pub mode: KeymapMode,
    pub view: KeymapView,
    pub selection: SelectionCondition,
    pub has_link: LinkCondition,
    pub page_kind: PageKind,
    pub table_editor: TableEditorCondition,
}

#[derive(Debug, Clone)]
pub struct KeyBindingSpec {
    pub sequence: Vec<NormalizedKey>,
    pub action: KeyActionSpec,
    pub condition: BindingCondition,
    pub label: Option<String>,
}

#[derive(Debug, Clone)]
pub struct DisabledActionSpec {
    pub action: KeyActionSpec,
    pub condition: BindingCondition,
}

impl KeyBindingSpec {
    pub(crate) fn from_command_config(config: &CommandBindingConfig) -> Result<Vec<Self>, String> {
        if config.disabled {
            return Ok(Vec::new());
        }

        if config.keys.is_empty() {
            return Err("keys must contain at least one key unless disabled = true".to_string());
        }

        let action = parse_command_id(&config.command_id)?;
        let conditions = expand_conditions(&config.when);
        let mut seen_sequences = HashSet::new();
        let mut specs = Vec::new();

        for key in &config.keys {
            let sequence = parse_key_sequence(key)?;
            if !seen_sequences.insert(sequence.clone()) {
                return Err(format!("duplicate key sequence '{}'", key));
            }

            for condition in &conditions {
                specs.push(Self {
                    sequence: sequence.clone(),
                    action: action.clone(),
                    condition: *condition,
                    label: None,
                });
            }
        }

        Ok(specs)
    }
}

fn expand_conditions(when: &CommandWhenConfig) -> Vec<BindingCondition> {
    let modes = if when.mode.is_empty() {
        vec![KeymapMode::Any]
    } else {
        when.mode.clone()
    };
    let views = if when.view.is_empty() {
        vec![KeymapView::Any]
    } else {
        when.view.clone()
    };
    let selections = if when.selection.is_empty() {
        vec![SelectionCondition::Any]
    } else {
        when.selection.clone()
    };
    let page_kinds = if when.page_kind.is_empty() {
        vec![PageKind::Any]
    } else {
        when.page_kind.clone()
    };
    let table_editor_conditions = vec![when.table_editor];

    let mut conditions = Vec::new();
    for mode in modes {
        for view in &views {
            for selection in &selections {
                for page_kind in &page_kinds {
                    for table_editor in &table_editor_conditions {
                        conditions.push(BindingCondition {
                            mode,
                            view: *view,
                            selection: *selection,
                            has_link: when.has_link,
                            page_kind: *page_kind,
                            table_editor: *table_editor,
                        });
                    }
                }
            }
        }
    }

    conditions
}

fn parse_key_sequence(raw: &str) -> Result<Vec<NormalizedKey>, String> {
    let parts: Vec<&str> = raw.split_whitespace().collect();
    if parts.is_empty() {
        return Err("keys must contain at least one key".to_string());
    }

    let keys = parts
        .into_iter()
        .map(parse_key_string)
        .collect::<Result<Vec<_>, _>>()?;

    Ok(canonicalize_configured_sequence(keys))
}

/// Produces the identity used by configured-sequence validation. Runtime event
/// normalization remains unchanged until the pending dispatcher work.
pub(crate) fn canonicalize_configured_sequence(sequence: Vec<NormalizedKey>) -> Vec<NormalizedKey> {
    sequence
        .into_iter()
        .enumerate()
        .map(|(index, key)| crate::ui::input::canonical_keymap_identity(&key, index > 0))
        .collect()
}

/// Validates a configured key sequence with the same parser used for bindings.
pub(crate) fn validate_key_sequence(raw: &str) -> Result<Vec<NormalizedKey>, String> {
    parse_key_sequence(raw)
}

fn parse_key_string(raw: &str) -> Result<NormalizedKey, String> {
    let mut modifiers = NormalizedModifiers::none();
    let mut key_token: Option<String> = None;

    for part in raw.split('+') {
        let token = part.trim();
        if token.is_empty() {
            continue;
        }

        match token.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => modifiers.ctrl = true,
            "alt" => modifiers.alt = true,
            "shift" => modifiers.shift = true,
            _ => {
                if key_token.is_some() {
                    return Err(format!(
                        "multiple key tokens in '{}'; use a single key",
                        raw
                    ));
                }
                key_token = Some(token.to_string());
            }
        }
    }

    let mut key_token = key_token.ok_or_else(|| format!("missing key token in '{}'", raw))?;
    if key_token.eq_ignore_ascii_case("backtab") {
        modifiers.shift = true;
        key_token = "Tab".to_string();
    }
    let code = parse_key_code(&key_token)?;

    if let NormalizedKeyCode::Char(c) = code
        && crate::ui::input::is_printable_char(c)
        && modifiers.shift
    {
        return Err(format!(
            "printable key '{}' must be configured as the literal character instead of Shift+{}",
            c, key_token
        ));
    }

    Ok(NormalizedKey::new(code, modifiers))
}

fn parse_key_code(token: &str) -> Result<NormalizedKeyCode, String> {
    let lowered = token.to_ascii_lowercase();

    if lowered == "space" {
        return Ok(NormalizedKeyCode::Char(' '));
    }

    if lowered == "enter" {
        return Ok(NormalizedKeyCode::Enter);
    }

    if lowered == "backspace" {
        return Ok(NormalizedKeyCode::Backspace);
    }

    if lowered == "tab" {
        return Ok(NormalizedKeyCode::Tab);
    }

    if lowered == "esc" || lowered == "escape" {
        return Ok(NormalizedKeyCode::Escape);
    }

    if lowered == "left" {
        return Ok(NormalizedKeyCode::Left);
    }

    if lowered == "right" {
        return Ok(NormalizedKeyCode::Right);
    }

    if lowered == "up" {
        return Ok(NormalizedKeyCode::Up);
    }

    if lowered == "down" {
        return Ok(NormalizedKeyCode::Down);
    }

    if lowered == "home" {
        return Ok(NormalizedKeyCode::Home);
    }

    if lowered == "end" {
        return Ok(NormalizedKeyCode::End);
    }

    if lowered == "pageup" || lowered == "page_up" {
        return Ok(NormalizedKeyCode::PageUp);
    }

    if lowered == "pagedown" || lowered == "page_down" {
        return Ok(NormalizedKeyCode::PageDown);
    }

    if lowered == "delete" || lowered == "del" {
        return Ok(NormalizedKeyCode::Delete);
    }

    if lowered == "insert" || lowered == "ins" {
        return Ok(NormalizedKeyCode::Insert);
    }

    if let Some(number) = lowered.strip_prefix('f')
        && let Ok(value) = number.parse::<u8>()
        && (1..=12).contains(&value)
    {
        return Ok(NormalizedKeyCode::F(value));
    }

    let mut chars = token.chars();
    let first = chars.next().ok_or_else(|| "empty key token".to_string())?;
    if chars.next().is_none() {
        return Ok(NormalizedKeyCode::Char(first));
    }

    Err(format!(
        "unsupported key token '{}'; use a named key or single character",
        token
    ))
}

pub(crate) fn parse_command_id(value: &str) -> Result<KeyActionSpec, String> {
    let entry =
        command_registry_entry(value).ok_or_else(|| format!("unknown command_id '{value}'"))?;
    Ok(key_action_spec_from_registry_entry(entry, 0))
}

pub(crate) fn key_action_spec_from_registry_entry(
    entry: &CommandRegistryEntry,
    current_wrap_width: usize,
) -> KeyActionSpec {
    match entry.descriptor.materialize(current_wrap_width) {
        ExecutableDescriptor::Core(command) => KeyActionSpec::Command(command),
        ExecutableDescriptor::App(action) => KeyActionSpec::App(action),
        ExecutableDescriptor::Resolver(ResolverAction::OpenActive) => {
            KeyActionSpec::Command(Command::OpenActionableTarget)
        }
        ExecutableDescriptor::Resolver(ResolverAction::OpenInReferencePane) => {
            KeyActionSpec::Command(Command::OpenActionableTargetInReferencePane)
        }
        ExecutableDescriptor::TableOpen => KeyActionSpec::None,
    }
}

/// Get the path to the global keymap configuration file.
///
/// Resolution order:
/// 1. Linux/macOS: `$XDG_CONFIG_HOME/sinota/keymap.toml`
/// 2. Linux/macOS fallback: `$HOME/.config/sinota/keymap.toml`
/// 3. Windows: `%APPDATA%\sinota\keymap.toml`
/// 4. Ultimate fallback: `./keymap.toml`
pub fn get_global_keymap_path() -> PathBuf {
    #[cfg(not(target_os = "windows"))]
    {
        if let Ok(xdg_config) = std::env::var("XDG_CONFIG_HOME") {
            return PathBuf::from(xdg_config).join("sinota").join("keymap.toml");
        }
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home)
                .join(".config")
                .join("sinota")
                .join("keymap.toml");
        }
    }

    #[cfg(target_os = "windows")]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            return PathBuf::from(appdata).join("sinota").join("keymap.toml");
        }
    }

    PathBuf::from("./keymap.toml")
}

/// A public, stable executable descriptor materialized by consumers when needed.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ExecutableDescriptor {
    Core(Command),
    App(AppAction),
    Resolver(ResolverAction),
    TableOpen,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ResolverAction {
    OpenActive,
    OpenInReferencePane,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CommandListVisibility {
    Executable,
    TableOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum NamespaceId {
    Git,
    TableEditor,
    TimeTracking,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct NamespaceCatalogEntry {
    pub id: NamespaceId,
    pub namespace_id: &'static str,
    pub short_label_key: &'static str,
}

const NAMESPACE_CATALOG: &[NamespaceCatalogEntry] = &[
    NamespaceCatalogEntry {
        id: NamespaceId::Git,
        namespace_id: "git",
        short_label_key: "commands.namespaces.git",
    },
    NamespaceCatalogEntry {
        id: NamespaceId::TableEditor,
        namespace_id: "table_editor",
        short_label_key: "commands.namespaces.table_editor",
    },
    NamespaceCatalogEntry {
        id: NamespaceId::TimeTracking,
        namespace_id: "time_tracking",
        short_label_key: "commands.namespaces.time_tracking",
    },
];

pub(crate) fn command_registry_namespaces() -> &'static [NamespaceCatalogEntry] {
    NAMESPACE_CATALOG
}

/// An availability constraint is explicitly dimensioned so consumers never infer
/// behavior from an ID, descriptor, namespace, or label.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RegistryDimension {
    Surface,
    Mode,
    View,
    Selection,
    PageKind,
    TableEditor,
    Dialog,
    Requires,
    Behavior,
    InputOwner,
    BestEffort,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RegistryToken {
    pub dimension: RegistryDimension,
    pub value: &'static str,
}

impl RegistryToken {
    pub const fn new(dimension: RegistryDimension, value: &'static str) -> Self {
        Self { dimension, value }
    }

    #[cfg(test)]
    fn oracle_value(self) -> String {
        let prefix = match self.dimension {
            RegistryDimension::Surface => "surface",
            RegistryDimension::Mode => "mode",
            RegistryDimension::View => "view",
            RegistryDimension::Selection => "selection",
            RegistryDimension::PageKind => "page_kind",
            RegistryDimension::TableEditor => "table_editor",
            RegistryDimension::Dialog => "dialog",
            RegistryDimension::Requires => "requires",
            RegistryDimension::Behavior => "behavior",
            RegistryDimension::InputOwner => "input_owner",
            RegistryDimension::BestEffort => "best_effort",
        };
        if self.dimension == RegistryDimension::BestEffort {
            prefix.to_owned()
        } else {
            format!("{prefix}:{}", self.value)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LabelMetadata {
    pub short_key: &'static str,
    pub long_key: &'static str,
    pub interpolation_index: Option<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct StandardSequence {
    pub keys: &'static str,
    pub applicability: &'static [RegistryToken],
}

/// Closed, matcher-facing representation of standard-sequence applicability.
///
/// Registry declarations remain static source data. Materialising them through
/// this enum rejects unknown values before an effective keymap can be used and
/// preserves the complete ordered token list as part of built-in identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StandardBindingApplicability {
    SurfaceOrdinary,
    ModeEdit,
    ModeSelect,
    ViewSingle,
    ViewBlockExcerpt,
    ViewJournal,
    ViewNotJournal,
    ViewTasksOverview,
    SelectionNone,
    SelectionCharacter,
    SelectionSingle,
    PageKindNormal,
    PageKindJournal,
    TableEditorInactive,
    TableEditorActiveNavigation,
    DialogDeleteConfirmation,
    RequiresCharacterSelection,
    RequiresFencedCodeBlock,
    RequiresMultiBlockSelection,
    InputOwnerViewSearch,
    BestEffort,
}

impl StandardBindingApplicability {
    pub(crate) fn parse_all(tokens: &[RegistryToken]) -> Result<Vec<Self>, String> {
        let mut parsed = Vec::with_capacity(tokens.len());
        for token in tokens {
            let value = Self::parse(*token)?;
            if parsed.contains(&value) {
                return Err(format!(
                    "duplicate standard applicability token {:?}:{}",
                    token.dimension, token.value
                ));
            }
            parsed.push(value);
        }
        Ok(parsed)
    }

    fn parse(token: RegistryToken) -> Result<Self, String> {
        let value = match (token.dimension, token.value) {
            (RegistryDimension::Surface, "ordinary") => Self::SurfaceOrdinary,
            (RegistryDimension::Mode, "edit") => Self::ModeEdit,
            (RegistryDimension::Mode, "select") => Self::ModeSelect,
            (RegistryDimension::View, "single") => Self::ViewSingle,
            (RegistryDimension::View, "block_excerpt") => Self::ViewBlockExcerpt,
            (RegistryDimension::View, "journal") => Self::ViewJournal,
            (RegistryDimension::View, "not_journal") => Self::ViewNotJournal,
            (RegistryDimension::View, "tasks_overview") => Self::ViewTasksOverview,
            (RegistryDimension::Selection, "none") => Self::SelectionNone,
            (RegistryDimension::Selection, "character") => Self::SelectionCharacter,
            (RegistryDimension::Selection, "single") => Self::SelectionSingle,
            (RegistryDimension::PageKind, "normal") => Self::PageKindNormal,
            (RegistryDimension::PageKind, "journal") => Self::PageKindJournal,
            (RegistryDimension::TableEditor, "inactive") => Self::TableEditorInactive,
            (RegistryDimension::TableEditor, "active_navigation") => {
                Self::TableEditorActiveNavigation
            }
            (RegistryDimension::Dialog, "delete_confirmation") => Self::DialogDeleteConfirmation,
            (RegistryDimension::Requires, "character_selection") => {
                Self::RequiresCharacterSelection
            }
            (RegistryDimension::Requires, "fenced_code_block") => Self::RequiresFencedCodeBlock,
            (RegistryDimension::Requires, "multi_block_selection") => {
                Self::RequiresMultiBlockSelection
            }
            (RegistryDimension::InputOwner, "view_search") => Self::InputOwnerViewSearch,
            (RegistryDimension::BestEffort, "") => Self::BestEffort,
            _ => {
                return Err(format!(
                    "unsupported standard applicability token {:?}:{}",
                    token.dimension, token.value
                ));
            }
        };
        Ok(value)
    }
}

/// Typed core descriptors are the sole registry identity and command source.
/// They deliberately do not resolve an ID through the legacy keymap parser.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CoreCommandDescriptor {
    DeleteBackward,
    DeleteForward,
    DeleteWordBackward,
    DeleteWordForward,
    SplitBlock,
    InsertTextNewline,
    CycleTaskStatus,
    Indent,
    Outdent,
    MoveUp,
    MoveDown,
    MoveLeft,
    MoveRight,
    MoveWordLeft,
    MoveWordRight,
    Home,
    End,
    DocumentHome,
    DocumentEnd,
    EnterSelectionMode,
    EnterEditFromSelection,
    OpenTaskSourceFromSelection,
    ClearSelection,
    SelectNextBlock,
    SelectPrevBlock,
    SelectPageUp,
    SelectPageDown,
    MoveSelectionUp,
    MoveSelectionDown,
    DeleteSelectionSubtree,
    ToggleBlockCollapse,
    CollapseBlock,
    ExpandBlock,
    ToggleNumberedList,
    ExtendSelectionLeft,
    ExtendSelectionRight,
    ExtendSelectionUp,
    ExtendSelectionDown,
    ExtendSelectionHome,
    ExtendSelectionEnd,
    ExtendSelectionWordLeft,
    ExtendSelectionWordRight,
    DeleteSelection,
    ExtendBlockSelectionUp,
    ExtendBlockSelectionDown,
    DeleteMultiBlockSelection,
    IndentMultiBlockSelection,
    OutdentMultiBlockSelection,
    CopySelection,
    CutSelection,
    PasteFromClipboard,
    CopyCodeBlockToClipboard,
    CopyBlockSelection,
    CutBlockSelection,
    PasteBlocksFromClipboard,
    CopyBlockReference,
    Undo,
    Redo,
    GoToPageProperty,
    ToggleJournalStream,
    JumpToTodayAndEdit,
    JumpToPreviousDay,
    JumpToNextDay,
    OpenConfigFile,
    OpenTasksOverview,
    StartTaskTracking,
    PauseTaskTracking,
    FinishTaskTracking,
    OpenTaskDueDialog,
    OpenTaskPriorityDialog,
    ToggleTasksOverviewGrouping,
    ToggleTasksOverviewCompleted,
    OpenBlockExcerpt,
    OpenPageSearch,
    FindNextMatch,
    FindPreviousMatch,
    FollowLink,
    FollowLinkInReferencePane,
    OpenFirstLink,
    OpenLinkAtIndex0,
    OpenLinkAtIndex1,
    OpenLinkAtIndex2,
    OpenLinkAtIndex3,
    OpenLinkAtIndex4,
    OpenLinkAtIndex5,
    OpenLinkAtIndex6,
    OpenLinkAtIndex7,
    OpenLinkAtIndex8,
    OpenLinkAtIndex9,
    DismissAlerts,
    OpenRenamePageDialog,
    OpenDeletePageDialog,
    OpenMovePageToWorkspaceDialog,
    MovePageToWorkspaceSelectAllLinkedPages,
    MovePageToWorkspaceDeselectAllLinkedPages,
    ConfirmDeletePage,
    NavigateBack,
    NavigateForward,
    OpenCurrentTargetInReferencePane,
    OpenSelectedSourceInReferencePane,
    CloseReferencePane,
    FocusOtherPane,
    ScrollReferencePaneUp,
    ScrollReferencePaneDown,
    GitCommit,
    GitPullRebase,
    GitFetch,
    TableMoveCursorUp,
    TableMoveCursorDown,
    TableMoveCursorLeft,
    TableMoveCursorRight,
    TableNextCell,
    TablePrevCell,
    TableEnterCellEdit,
    TableCloseEditor,
    TableInsertRowBelow,
    TableInsertRowAbove,
    TableInsertColRight,
    TableInsertColLeft,
    TableDeleteRow,
    TableDeleteCol,
    TableMoveRowUp,
    TableMoveRowDown,
    TableMoveColLeft,
    TableMoveColRight,
    TableCycleAlignment,
}

impl CoreCommandDescriptor {
    fn materialize(self) -> Command {
        match self {
            Self::DeleteBackward => Command::DeleteBackward,
            Self::DeleteForward => Command::DeleteForward,
            Self::DeleteWordBackward => Command::DeleteWordBackward,
            Self::DeleteWordForward => Command::DeleteWordForward,
            Self::SplitBlock => Command::SplitBlock,
            Self::InsertTextNewline => Command::InsertText {
                text: "\n".to_string(),
            },
            Self::CycleTaskStatus => Command::CycleTaskStatus,
            Self::Indent => Command::Indent,
            Self::Outdent => Command::Outdent,
            Self::MoveUp => Command::MoveUp,
            Self::MoveDown => Command::MoveDown,
            Self::MoveLeft => Command::MoveLeft,
            Self::MoveRight => Command::MoveRight,
            Self::MoveWordLeft => Command::MoveWordLeft,
            Self::MoveWordRight => Command::MoveWordRight,
            Self::Home => Command::Home,
            Self::End => Command::End,
            Self::DocumentHome => Command::DocumentHome,
            Self::DocumentEnd => Command::DocumentEnd,
            Self::EnterSelectionMode => Command::EnterSelectionMode,
            Self::EnterEditFromSelection => Command::EnterEditFromSelection,
            Self::OpenTaskSourceFromSelection => Command::OpenTaskSourceFromSelection,
            Self::ClearSelection => Command::ClearSelection,
            Self::SelectNextBlock => Command::SelectNextBlock,
            Self::SelectPrevBlock => Command::SelectPrevBlock,
            Self::SelectPageUp => Command::SelectPageUp,
            Self::SelectPageDown => Command::SelectPageDown,
            Self::MoveSelectionUp => Command::MoveSelectionUp,
            Self::MoveSelectionDown => Command::MoveSelectionDown,
            Self::DeleteSelectionSubtree => Command::DeleteSelectionSubtree,
            Self::ToggleBlockCollapse => Command::ToggleBlockCollapse,
            Self::CollapseBlock => Command::CollapseBlock,
            Self::ExpandBlock => Command::ExpandBlock,
            Self::ToggleNumberedList => Command::ToggleNumberedList,
            Self::ExtendSelectionLeft => Command::ExtendSelectionLeft,
            Self::ExtendSelectionRight => Command::ExtendSelectionRight,
            Self::ExtendSelectionUp => Command::ExtendSelectionUp,
            Self::ExtendSelectionDown => Command::ExtendSelectionDown,
            Self::ExtendSelectionHome => Command::ExtendSelectionHome,
            Self::ExtendSelectionEnd => Command::ExtendSelectionEnd,
            Self::ExtendSelectionWordLeft => Command::ExtendSelectionWordLeft,
            Self::ExtendSelectionWordRight => Command::ExtendSelectionWordRight,
            Self::DeleteSelection => Command::DeleteSelection,
            Self::ExtendBlockSelectionUp => Command::ExtendBlockSelectionUp,
            Self::ExtendBlockSelectionDown => Command::ExtendBlockSelectionDown,
            Self::DeleteMultiBlockSelection => Command::DeleteMultiBlockSelection,
            Self::IndentMultiBlockSelection => Command::IndentMultiBlockSelection,
            Self::OutdentMultiBlockSelection => Command::OutdentMultiBlockSelection,
            Self::CopySelection => Command::CopySelection,
            Self::CutSelection => Command::CutSelection,
            Self::PasteFromClipboard => Command::PasteFromClipboard,
            Self::CopyCodeBlockToClipboard => Command::CopyCodeBlockToClipboard,
            Self::CopyBlockSelection => Command::CopyBlockSelection,
            Self::CutBlockSelection => Command::CutBlockSelection,
            Self::PasteBlocksFromClipboard => Command::PasteBlocksFromClipboard,
            Self::CopyBlockReference => Command::CopyBlockReference,
            Self::Undo => Command::Undo,
            Self::Redo => Command::Redo,
            Self::GoToPageProperty => Command::GoToPageProperty,
            Self::ToggleJournalStream => Command::ToggleJournalStream,
            Self::JumpToTodayAndEdit => Command::JumpToTodayAndEdit,
            Self::JumpToPreviousDay => Command::JumpToPreviousDay,
            Self::JumpToNextDay => Command::JumpToNextDay,
            Self::OpenConfigFile => Command::OpenConfigFile,
            Self::OpenTasksOverview => Command::OpenTasksOverview,
            Self::StartTaskTracking => Command::StartTaskTracking,
            Self::PauseTaskTracking => Command::PauseTaskTracking,
            Self::FinishTaskTracking => Command::FinishTaskTracking,
            Self::OpenTaskDueDialog => Command::OpenTaskDueDialog,
            Self::OpenTaskPriorityDialog => Command::OpenTaskPriorityDialog,
            Self::ToggleTasksOverviewGrouping => Command::ToggleTasksOverviewGrouping,
            Self::ToggleTasksOverviewCompleted => Command::ToggleTasksOverviewCompleted,
            Self::OpenBlockExcerpt => Command::OpenBlockExcerpt,
            Self::OpenPageSearch => Command::OpenPageSearch,
            Self::FindNextMatch => Command::FindNextMatch,
            Self::FindPreviousMatch => Command::FindPreviousMatch,
            Self::FollowLink => Command::FollowLink,
            Self::FollowLinkInReferencePane => Command::FollowLinkInReferencePane,
            Self::OpenFirstLink => Command::OpenFirstLink,
            Self::OpenLinkAtIndex0 => Command::OpenLinkAtIndex { index: 0 },
            Self::OpenLinkAtIndex1 => Command::OpenLinkAtIndex { index: 1 },
            Self::OpenLinkAtIndex2 => Command::OpenLinkAtIndex { index: 2 },
            Self::OpenLinkAtIndex3 => Command::OpenLinkAtIndex { index: 3 },
            Self::OpenLinkAtIndex4 => Command::OpenLinkAtIndex { index: 4 },
            Self::OpenLinkAtIndex5 => Command::OpenLinkAtIndex { index: 5 },
            Self::OpenLinkAtIndex6 => Command::OpenLinkAtIndex { index: 6 },
            Self::OpenLinkAtIndex7 => Command::OpenLinkAtIndex { index: 7 },
            Self::OpenLinkAtIndex8 => Command::OpenLinkAtIndex { index: 8 },
            Self::OpenLinkAtIndex9 => Command::OpenLinkAtIndex { index: 9 },
            Self::DismissAlerts => Command::DismissAlerts,
            Self::OpenRenamePageDialog => Command::OpenRenamePageDialog,
            Self::OpenDeletePageDialog => Command::OpenDeletePageDialog,
            Self::OpenMovePageToWorkspaceDialog => Command::OpenMovePageToWorkspaceDialog,
            Self::MovePageToWorkspaceSelectAllLinkedPages => {
                Command::MovePageToWorkspaceSelectAllLinkedPages
            }
            Self::MovePageToWorkspaceDeselectAllLinkedPages => {
                Command::MovePageToWorkspaceDeselectAllLinkedPages
            }
            Self::ConfirmDeletePage => Command::ConfirmDeletePage,
            Self::NavigateBack => Command::NavigateBack,
            Self::NavigateForward => Command::NavigateForward,
            Self::OpenCurrentTargetInReferencePane => Command::OpenCurrentTargetInReferencePane,
            Self::OpenSelectedSourceInReferencePane => Command::OpenSelectedSourceInReferencePane,
            Self::CloseReferencePane => Command::CloseReferencePane,
            Self::FocusOtherPane => Command::FocusOtherPane,
            Self::ScrollReferencePaneUp => Command::ScrollReferencePaneUp,
            Self::ScrollReferencePaneDown => Command::ScrollReferencePaneDown,
            Self::GitCommit => Command::GitCommit,
            Self::GitPullRebase => Command::GitPullRebase,
            Self::GitFetch => Command::GitFetch,
            Self::TableMoveCursorUp => Command::TableMoveCursorUp,
            Self::TableMoveCursorDown => Command::TableMoveCursorDown,
            Self::TableMoveCursorLeft => Command::TableMoveCursorLeft,
            Self::TableMoveCursorRight => Command::TableMoveCursorRight,
            Self::TableNextCell => Command::TableNextCell,
            Self::TablePrevCell => Command::TablePrevCell,
            Self::TableEnterCellEdit => Command::TableEnterCellEdit,
            Self::TableCloseEditor => Command::TableCloseEditor,
            Self::TableInsertRowBelow => Command::TableInsertRowBelow,
            Self::TableInsertRowAbove => Command::TableInsertRowAbove,
            Self::TableInsertColRight => Command::TableInsertColRight,
            Self::TableInsertColLeft => Command::TableInsertColLeft,
            Self::TableDeleteRow => Command::TableDeleteRow,
            Self::TableDeleteCol => Command::TableDeleteCol,
            Self::TableMoveRowUp => Command::TableMoveRowUp,
            Self::TableMoveRowDown => Command::TableMoveRowDown,
            Self::TableMoveColLeft => Command::TableMoveColLeft,
            Self::TableMoveColRight => Command::TableMoveColRight,
            Self::TableCycleAlignment => Command::TableCycleAlignment,
        }
    }

    #[cfg(test)]
    fn oracle_identity(self) -> &'static str {
        match self {
            Self::DeleteBackward => "core:DeleteBackward",
            Self::DeleteForward => "core:DeleteForward",
            Self::DeleteWordBackward => "core:DeleteWordBackward",
            Self::DeleteWordForward => "core:DeleteWordForward",
            Self::SplitBlock => "core:SplitBlock",
            Self::InsertTextNewline => "core:InsertText:newline",
            Self::CycleTaskStatus => "core:CycleTaskStatus",
            Self::Indent => "core:Indent",
            Self::Outdent => "core:Outdent",
            Self::MoveUp => "core:MoveUp",
            Self::MoveDown => "core:MoveDown",
            Self::MoveLeft => "core:MoveLeft",
            Self::MoveRight => "core:MoveRight",
            Self::MoveWordLeft => "core:MoveWordLeft",
            Self::MoveWordRight => "core:MoveWordRight",
            Self::Home => "core:Home",
            Self::End => "core:End",
            Self::DocumentHome => "core:DocumentHome",
            Self::DocumentEnd => "core:DocumentEnd",
            Self::EnterSelectionMode => "core:EnterSelectionMode",
            Self::EnterEditFromSelection => "core:EnterEditFromSelection",
            Self::OpenTaskSourceFromSelection => "core:OpenTaskSourceFromSelection",
            Self::ClearSelection => "core:ClearSelection",
            Self::SelectNextBlock => "core:SelectNextBlock",
            Self::SelectPrevBlock => "core:SelectPrevBlock",
            Self::SelectPageUp => "core:SelectPageUp",
            Self::SelectPageDown => "core:SelectPageDown",
            Self::MoveSelectionUp => "core:MoveSelectionUp",
            Self::MoveSelectionDown => "core:MoveSelectionDown",
            Self::DeleteSelectionSubtree => "core:DeleteSelectionSubtree",
            Self::ToggleBlockCollapse => "core:ToggleBlockCollapse",
            Self::CollapseBlock => "core:CollapseBlock",
            Self::ExpandBlock => "core:ExpandBlock",
            Self::ToggleNumberedList => "core:ToggleNumberedList",
            Self::ExtendSelectionLeft => "core:ExtendSelectionLeft",
            Self::ExtendSelectionRight => "core:ExtendSelectionRight",
            Self::ExtendSelectionUp => "core:ExtendSelectionUp",
            Self::ExtendSelectionDown => "core:ExtendSelectionDown",
            Self::ExtendSelectionHome => "core:ExtendSelectionHome",
            Self::ExtendSelectionEnd => "core:ExtendSelectionEnd",
            Self::ExtendSelectionWordLeft => "core:ExtendSelectionWordLeft",
            Self::ExtendSelectionWordRight => "core:ExtendSelectionWordRight",
            Self::DeleteSelection => "core:DeleteSelection",
            Self::ExtendBlockSelectionUp => "core:ExtendBlockSelectionUp",
            Self::ExtendBlockSelectionDown => "core:ExtendBlockSelectionDown",
            Self::DeleteMultiBlockSelection => "core:DeleteMultiBlockSelection",
            Self::IndentMultiBlockSelection => "core:IndentMultiBlockSelection",
            Self::OutdentMultiBlockSelection => "core:OutdentMultiBlockSelection",
            Self::CopySelection => "core:CopySelection",
            Self::CutSelection => "core:CutSelection",
            Self::PasteFromClipboard => "core:PasteFromClipboard",
            Self::CopyCodeBlockToClipboard => "core:CopyCodeBlockToClipboard",
            Self::CopyBlockSelection => "core:CopyBlockSelection",
            Self::CutBlockSelection => "core:CutBlockSelection",
            Self::PasteBlocksFromClipboard => "core:PasteBlocksFromClipboard",
            Self::CopyBlockReference => "core:CopyBlockReference",
            Self::Undo => "core:Undo",
            Self::Redo => "core:Redo",
            Self::GoToPageProperty => "core:GoToPageProperty",
            Self::ToggleJournalStream => "core:ToggleJournalStream",
            Self::JumpToTodayAndEdit => "core:JumpToTodayAndEdit",
            Self::JumpToPreviousDay => "core:JumpToPreviousDay",
            Self::JumpToNextDay => "core:JumpToNextDay",
            Self::OpenConfigFile => "core:OpenConfigFile",
            Self::OpenTasksOverview => "core:OpenTasksOverview",
            Self::StartTaskTracking => "core:StartTaskTracking",
            Self::PauseTaskTracking => "core:PauseTaskTracking",
            Self::FinishTaskTracking => "core:FinishTaskTracking",
            Self::OpenTaskDueDialog => "core:OpenTaskDueDialog",
            Self::OpenTaskPriorityDialog => "core:OpenTaskPriorityDialog",
            Self::ToggleTasksOverviewGrouping => "core:ToggleTasksOverviewGrouping",
            Self::ToggleTasksOverviewCompleted => "core:ToggleTasksOverviewCompleted",
            Self::OpenBlockExcerpt => "core:OpenBlockExcerpt",
            Self::OpenPageSearch => "core:OpenPageSearch",
            Self::FindNextMatch => "core:FindNextMatch",
            Self::FindPreviousMatch => "core:FindPreviousMatch",
            Self::FollowLink => "core:FollowLink",
            Self::FollowLinkInReferencePane => "core:FollowLinkInReferencePane",
            Self::OpenFirstLink => "core:OpenFirstLink",
            Self::OpenLinkAtIndex0 => "core:OpenLinkAtIndex:0",
            Self::OpenLinkAtIndex1 => "core:OpenLinkAtIndex:1",
            Self::OpenLinkAtIndex2 => "core:OpenLinkAtIndex:2",
            Self::OpenLinkAtIndex3 => "core:OpenLinkAtIndex:3",
            Self::OpenLinkAtIndex4 => "core:OpenLinkAtIndex:4",
            Self::OpenLinkAtIndex5 => "core:OpenLinkAtIndex:5",
            Self::OpenLinkAtIndex6 => "core:OpenLinkAtIndex:6",
            Self::OpenLinkAtIndex7 => "core:OpenLinkAtIndex:7",
            Self::OpenLinkAtIndex8 => "core:OpenLinkAtIndex:8",
            Self::OpenLinkAtIndex9 => "core:OpenLinkAtIndex:9",
            Self::DismissAlerts => "core:DismissAlerts",
            Self::OpenRenamePageDialog => "core:OpenRenamePageDialog",
            Self::OpenDeletePageDialog => "core:OpenDeletePageDialog",
            Self::OpenMovePageToWorkspaceDialog => "core:OpenMovePageToWorkspaceDialog",
            Self::MovePageToWorkspaceSelectAllLinkedPages => {
                "core:MovePageToWorkspaceSelectAllLinkedPages"
            }
            Self::MovePageToWorkspaceDeselectAllLinkedPages => {
                "core:MovePageToWorkspaceDeselectAllLinkedPages"
            }
            Self::ConfirmDeletePage => "core:ConfirmDeletePage",
            Self::NavigateBack => "core:NavigateBack",
            Self::NavigateForward => "core:NavigateForward",
            Self::OpenCurrentTargetInReferencePane => "core:OpenCurrentTargetInReferencePane",
            Self::OpenSelectedSourceInReferencePane => "core:OpenSelectedSourceInReferencePane",
            Self::CloseReferencePane => "core:CloseReferencePane",
            Self::FocusOtherPane => "core:FocusOtherPane",
            Self::ScrollReferencePaneUp => "core:ScrollReferencePaneUp",
            Self::ScrollReferencePaneDown => "core:ScrollReferencePaneDown",
            Self::GitCommit => "core:GitCommit",
            Self::GitPullRebase => "core:GitPullRebase",
            Self::GitFetch => "core:GitFetch",
            Self::TableMoveCursorUp => "table:TableMoveCursorUp",
            Self::TableMoveCursorDown => "table:TableMoveCursorDown",
            Self::TableMoveCursorLeft => "table:TableMoveCursorLeft",
            Self::TableMoveCursorRight => "table:TableMoveCursorRight",
            Self::TableNextCell => "table:TableNextCell",
            Self::TablePrevCell => "table:TablePrevCell",
            Self::TableEnterCellEdit => "table:TableEnterCellEdit",
            Self::TableCloseEditor => "table:TableCloseEditor",
            Self::TableInsertRowBelow => "table:TableInsertRowBelow",
            Self::TableInsertRowAbove => "table:TableInsertRowAbove",
            Self::TableInsertColRight => "table:TableInsertColRight",
            Self::TableInsertColLeft => "table:TableInsertColLeft",
            Self::TableDeleteRow => "table:TableDeleteRow",
            Self::TableDeleteCol => "table:TableDeleteCol",
            Self::TableMoveRowUp => "table:TableMoveRowUp",
            Self::TableMoveRowDown => "table:TableMoveRowDown",
            Self::TableMoveColLeft => "table:TableMoveColLeft",
            Self::TableMoveColRight => "table:TableMoveColRight",
            Self::TableCycleAlignment => "table:TableCycleAlignment",
        }
    }
}

/// Static descriptor identity and materialization source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RegistryDescriptor {
    Core(CoreCommandDescriptor),
    App(AppAction),
    Resolver(ResolverAction),
    TableOpen,
}

impl RegistryDescriptor {
    pub(crate) fn materialize(self, current_wrap_width: usize) -> ExecutableDescriptor {
        match self {
            Self::Core(command) => ExecutableDescriptor::Core(command.materialize()),
            Self::App(action) => ExecutableDescriptor::App(action),
            Self::Resolver(ResolverAction::OpenActive) => {
                ExecutableDescriptor::Core(Command::OpenActionableTarget)
            }
            Self::Resolver(ResolverAction::OpenInReferencePane) => {
                ExecutableDescriptor::Core(Command::OpenActionableTargetInReferencePane)
            }
            Self::TableOpen => ExecutableDescriptor::Core(Command::OpenTableEditor {
                available_width: current_wrap_width.min(u16::MAX as usize) as u16,
            }),
        }
    }

    #[cfg(test)]
    fn oracle_identity(self) -> String {
        match self {
            Self::Core(command) => command.oracle_identity().to_owned(),
            Self::App(action) => format!("app:{action:?}"),
            Self::Resolver(ResolverAction::OpenActive) => "resolver:OpenActive".to_owned(),
            Self::Resolver(ResolverAction::OpenInReferencePane) => {
                "resolver:OpenInReferencePane".to_owned()
            }
            Self::TableOpen => "table_open:current_wrap_width_u16".to_owned(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RegistryDeclaration {
    pub id: &'static str,
    pub descriptor: RegistryDescriptor,
    pub availability: &'static [RegistryToken],
    pub command_list_visibility: CommandListVisibility,
    pub labels: LabelMetadata,
    pub namespace_path: &'static [NamespaceId],
    pub standard_sequences: &'static [StandardSequence],
    pub intentionally_unbound: bool,
}

pub(crate) type CommandRegistryEntry = RegistryDeclaration;

#[path = "command_registry_static.rs"]
mod command_registry_static;

/// Returns static, compile-time registry declarations. Lookup cannot parse or
/// allocate production TOML and unknown IDs simply return `None`.
pub(crate) fn command_registry() -> &'static [CommandRegistryEntry] {
    command_registry_static::DECLARATIONS
}

pub(crate) fn command_registry_entry(id: &str) -> Option<&'static CommandRegistryEntry> {
    command_registry().iter().find(|entry| entry.id == id)
}

/// A documented standard sequence that is retained as a permanent convenience
/// alias rather than being an input-normalization identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PermanentKeymapAlias {
    pub command_id: &'static str,
    pub keys: &'static str,
}

const PERMANENT_KEYMAP_ALIASES: &[PermanentKeymapAlias] = &[
    PermanentKeymapAlias {
        command_id: "copy_block_selection",
        keys: "Alt+C",
    },
    PermanentKeymapAlias {
        command_id: "copy_block_selection",
        keys: "Ctrl+Insert",
    },
    PermanentKeymapAlias {
        command_id: "copy_selection",
        keys: "Alt+C",
    },
    PermanentKeymapAlias {
        command_id: "copy_selection",
        keys: "Ctrl+Insert",
    },
    PermanentKeymapAlias {
        command_id: "cut_block_selection",
        keys: "Alt+X",
    },
    PermanentKeymapAlias {
        command_id: "cut_selection",
        keys: "Alt+X",
    },
    PermanentKeymapAlias {
        command_id: "delete_word_backward",
        keys: "Alt+Backspace",
    },
    PermanentKeymapAlias {
        command_id: "insert_newline",
        keys: "Shift+Enter",
    },
    PermanentKeymapAlias {
        command_id: "navigate_back",
        keys: "Alt+Left",
    },
    PermanentKeymapAlias {
        command_id: "navigate_forward",
        keys: "Alt+Right",
    },
    PermanentKeymapAlias {
        command_id: "open_help",
        keys: "?",
    },
    PermanentKeymapAlias {
        command_id: "open_link_1",
        keys: "Alt+1",
    },
    PermanentKeymapAlias {
        command_id: "open_link_2",
        keys: "Alt+2",
    },
    PermanentKeymapAlias {
        command_id: "open_link_3",
        keys: "Alt+3",
    },
    PermanentKeymapAlias {
        command_id: "open_link_4",
        keys: "Alt+4",
    },
    PermanentKeymapAlias {
        command_id: "open_link_5",
        keys: "Alt+5",
    },
    PermanentKeymapAlias {
        command_id: "open_link_6",
        keys: "Alt+6",
    },
    PermanentKeymapAlias {
        command_id: "open_link_7",
        keys: "Alt+7",
    },
    PermanentKeymapAlias {
        command_id: "open_link_8",
        keys: "Alt+8",
    },
    PermanentKeymapAlias {
        command_id: "open_link_9",
        keys: "Alt+9",
    },
    PermanentKeymapAlias {
        command_id: "open_link_10",
        keys: "Alt+0",
    },
    PermanentKeymapAlias {
        command_id: "paste_blocks_from_clipboard",
        keys: "Alt+V",
    },
    PermanentKeymapAlias {
        command_id: "paste_from_clipboard",
        keys: "Alt+V",
    },
];

pub(crate) fn permanent_keymap_aliases() -> &'static [PermanentKeymapAlias] {
    PERMANENT_KEYMAP_ALIASES
}

/// Terminal input identities normalized before standard-keymap matching.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct InputNormalizationIdentity {
    pub input: &'static str,
    pub canonical_key: &'static str,
    pub note: &'static str,
}

const INPUT_NORMALIZATION_IDENTITIES: &[InputNormalizationIdentity] = &[
    InputNormalizationIdentity {
        input: "Native Backspace",
        canonical_key: "Backspace",
        note: "Preserves distinguishable modifiers.",
    },
    InputNormalizationIdentity {
        input: "U+0008 Backspace form",
        canonical_key: "Backspace",
        note: "Only when delivered as a Backspace form; explicit Ctrl+h stays Ctrl+h.",
    },
    InputNormalizationIdentity {
        input: "U+007F Backspace form",
        canonical_key: "Backspace",
        note: "Only when delivered as a Backspace form; Ctrl+Delete remains distinct.",
    },
    InputNormalizationIdentity {
        input: "Esc configuration spelling",
        canonical_key: "Escape",
        note: "Esc and Escape name one configurable key.",
    },
];

pub(crate) fn input_normalization_identities() -> &'static [InputNormalizationIdentity] {
    INPUT_NORMALIZATION_IDENTITIES
}

pub(crate) fn command_registry_entry_for_command(
    command: &Command,
) -> Option<&'static CommandRegistryEntry> {
    command_registry().iter().find(|entry| {
        matches!(
            entry.descriptor.materialize(0),
            ExecutableDescriptor::Core(ref registered) if registered == command
        )
    })
}

pub(crate) fn command_registry_entry_for_app_action(
    action: AppAction,
) -> Option<&'static CommandRegistryEntry> {
    command_registry().iter().find(|entry| {
        matches!(
            entry.descriptor,
            RegistryDescriptor::App(registered) if registered == action
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_command_centric_keymap_config() {
        let config: KeymapConfig = toml::from_str(
            r#"
[keymap]
disable_defaults = true

[commands.open_quick_open]
keys = ["Ctrl+P", "Space p"]

[commands.follow_link]
keys = ["Enter", "l"]
when = { mode = ["select"], has_link = true }
"#,
        )
        .expect("valid config");

        assert!(config.keymap.disable_defaults);
        assert_eq!(config.commands.len(), 2);
        let quick_open = config
            .commands
            .iter()
            .find(|command| command.command_id == "open_quick_open")
            .expect("open_quick_open command present");
        assert_eq!(quick_open.keys, vec!["Ctrl+P", "Space p"]);

        let follow_link = config
            .commands
            .iter()
            .find(|command| command.command_id == "follow_link")
            .expect("follow_link command present");
        assert_eq!(follow_link.when.mode, vec![KeymapMode::Select]);
        assert_eq!(follow_link.when.has_link, LinkCondition::Present);
    }

    #[test]
    fn parses_table_editor_condition() {
        let config: KeymapConfig = toml::from_str(
            r#"
[commands.table_move_cursor_up]
keys = ["Up"]
when = { table_editor = "active" }
"#,
        )
        .expect("valid config");

        assert_eq!(config.commands.len(), 1);
        assert_eq!(
            config.commands[0].when.table_editor,
            TableEditorCondition::Active
        );
    }

    #[test]
    fn skips_command_entries_with_unknown_fields() {
        let config: KeymapConfig = toml::from_str(
            r#"
[commands.open_quick_open]
keys = ["Ctrl+P"]
surprise = true

[commands.move_down]
keys = ["Ctrl+J"]
"#,
        )
        .expect("config should still parse");

        assert_eq!(config.commands.len(), 1);
        assert_eq!(config.commands[0].command_id, "move_down");
    }

    #[test]
    fn resolve_bindings_rejects_unknown_command_ids() {
        let config: KeymapConfig = toml::from_str(
            r#"
[commands.not_a_real_command]
keys = ["Ctrl+P"]
"#,
        )
        .expect("valid config shape");

        assert!(config.resolve_bindings().is_empty());
    }

    #[test]
    fn resolve_bindings_rejects_duplicate_keys_inside_command() {
        let config: KeymapConfig = toml::from_str(
            r#"
[commands.open_quick_open]
keys = ["Ctrl+P", "Ctrl+P"]
"#,
        )
        .expect("valid config shape");

        assert!(config.resolve_bindings().is_empty());
    }

    #[test]
    fn collects_invalid_raw_command_entry_warnings() {
        let config: KeymapConfig = toml::from_str(
            r#"
[commands.open_quick_open]
keys = ["Ctrl+P"]
surprise = true
"#,
        )
        .expect("config should still parse");

        assert_eq!(config.warnings.len(), 1);
        assert!(matches!(
            &config.warnings[0],
            KeymapStartupWarning::InvalidCommandEntry { command_id, .. }
            if command_id == "open_quick_open"
        ));
    }

    #[test]
    fn load_report_collects_read_error_warning() {
        // Sanitize the thread name for use in a path — full test paths
        // contain `::` which is an illegal filename character on Windows.
        let raw_name = std::thread::current()
            .name()
            .unwrap_or("unnamed")
            .to_string();
        let safe_name: String = raw_name
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        let dir_path = std::env::temp_dir().join(format!(
            "sinota-keymap-test-{}-{}",
            std::process::id(),
            safe_name
        ));
        std::fs::create_dir_all(&dir_path).expect("create temp dir");
        let (_config, report) = KeymapConfig::load_from_path_with_report(&dir_path);

        assert_eq!(report.status, KeymapLoadStatus::ReadError);
        assert_eq!(report.warnings.len(), 1);
        assert!(matches!(
            &report.warnings[0],
            KeymapStartupWarning::ReadError { path, .. } if path == &dir_path
        ));

        let _ = std::fs::remove_dir(&dir_path);
    }

    #[test]
    fn resolve_bindings_rejects_shift_plus_printable_character() {
        let config: KeymapConfig = toml::from_str(
            r#"
[commands.open_help]
keys = ["Shift+?"]
"#,
        )
        .expect("valid config shape");

        assert!(config.resolve_bindings().is_empty());
    }

    #[test]
    fn resolve_bindings_preserves_uppercase_printable_character_literal() {
        let config: KeymapConfig = toml::from_str(
            r#"
[commands.redo]
keys = ["Ctrl+Z"]
"#,
        )
        .expect("valid config shape");

        let bindings = config.resolve_bindings();
        assert_eq!(bindings.len(), 1);
        assert_eq!(bindings[0].sequence[0].code, NormalizedKeyCode::Char('z'));
        assert!(bindings[0].sequence[0].modifiers.ctrl);
        assert!(!bindings[0].sequence[0].modifiers.shift);
    }

    #[test]
    fn pck5_arbitrary_non_empty_sequences_and_identity_normalization() {
        assert!(validate_key_sequence("").is_err());
        assert_eq!(validate_key_sequence("F1").unwrap().len(), 1);
        let sequence = validate_key_sequence("Ctrl+K G C z q").unwrap();
        assert_eq!(sequence.len(), 5);
        assert_eq!(sequence[0].code, NormalizedKeyCode::Char('k'));
        assert_eq!(sequence[1].code, NormalizedKeyCode::Char('g'));
        assert_eq!(sequence[2].code, NormalizedKeyCode::Char('c'));
    }

    #[test]
    fn pck5_direct_literal_case_is_preserved_but_continuations_normalize() {
        assert_ne!(
            validate_key_sequence("F").unwrap(),
            validate_key_sequence("f").unwrap()
        );
        assert_eq!(
            validate_key_sequence("g F").unwrap(),
            validate_key_sequence("g f").unwrap()
        );
        assert_eq!(
            validate_key_sequence("Alt+F").unwrap(),
            validate_key_sequence("Alt+f").unwrap()
        );
    }

    fn command_registry_oracle() -> toml::value::Table {
        toml::from_str::<toml::Value>(include_str!("tests/fixtures/command_registry.toml"))
            .expect("approved command registry oracle must parse")["commands"]
            .as_table()
            .expect("approved command registry oracle must contain commands")
            .clone()
    }

    fn oracle_strings(entry: &toml::value::Table, field: &str) -> Vec<String> {
        entry[field]
            .as_array()
            .expect("oracle array field")
            .iter()
            .map(|value| value.as_str().expect("oracle string member").to_owned())
            .collect()
    }

    fn token_values(tokens: &[RegistryToken]) -> Vec<String> {
        tokens.iter().map(|token| token.oracle_value()).collect()
    }

    fn sequence_values(sequences: &[StandardSequence]) -> Vec<String> {
        sequences
            .iter()
            .map(|sequence| {
                format!(
                    "{}|{}",
                    sequence.keys,
                    token_values(sequence.applicability).join(",")
                )
            })
            .collect()
    }

    fn namespace_values(path: &[NamespaceId]) -> Vec<&'static str> {
        path.iter()
            .map(|id| {
                command_registry_namespaces()
                    .iter()
                    .find(|entry| entry.id == *id)
                    .expect("namespace is catalogued")
                    .namespace_id
            })
            .collect()
    }

    fn materialized_oracle_identity(descriptor: ExecutableDescriptor) -> String {
        match descriptor {
            ExecutableDescriptor::Core(Command::InsertText { text }) if text == "\n" => {
                "core:InsertText:newline".to_owned()
            }
            ExecutableDescriptor::Core(Command::OpenLinkAtIndex { index }) => {
                format!("core:OpenLinkAtIndex:{index}")
            }
            ExecutableDescriptor::Core(Command::OpenTableEditor { .. }) => {
                "table_open:current_wrap_width_u16".to_owned()
            }
            ExecutableDescriptor::Core(command) => {
                let command = format!("{command:?}");
                let prefix = if command.starts_with("Table") {
                    "table"
                } else {
                    "core"
                };
                format!("{prefix}:{command}")
            }
            ExecutableDescriptor::App(action) => format!("app:{action:?}"),
            ExecutableDescriptor::Resolver(ResolverAction::OpenActive) => {
                "resolver:OpenActive".to_owned()
            }
            ExecutableDescriptor::Resolver(ResolverAction::OpenInReferencePane) => {
                "resolver:OpenInReferencePane".to_owned()
            }
            ExecutableDescriptor::TableOpen => {
                unreachable!("table open materializes to a core command")
            }
        }
    }

    fn locale_value<'a>(locale: &'a serde_yaml::Value, key: &str) -> Option<&'a serde_yaml::Value> {
        key.split('.')
            .try_fold(locale, |value, part| value.get(part))
    }

    #[test]
    fn command_registry_oracle_matches_approved_ids_and_metadata() {
        let oracle = command_registry_oracle();
        assert_eq!(oracle.len(), 134);
        assert_eq!(command_registry().len(), 134);
        let actual_ids = command_registry()
            .iter()
            .map(|entry| entry.id)
            .collect::<HashSet<_>>();
        let expected_ids = oracle.keys().map(String::as_str).collect::<HashSet<_>>();
        assert_eq!(actual_ids.len(), 134, "duplicate registry IDs");
        assert_eq!(actual_ids, expected_ids, "missing or extra registry IDs");

        for (id, expected) in &oracle {
            let expected = expected.as_table().expect("oracle command table");
            assert_eq!(
                expected.len(),
                8 + usize::from(expected.contains_key("label_index")),
                "incomplete oracle row: {id}"
            );
            let actual = command_registry_entry(id).expect("oracle ID is registered");
            assert_eq!(
                actual.descriptor.oracle_identity(),
                expected["descriptor"].as_str().unwrap(),
                "{id}"
            );
            assert_eq!(
                token_values(actual.availability),
                oracle_strings(expected, "availability"),
                "{id}"
            );
            assert_eq!(
                actual.command_list_visibility,
                if expected["visibility"].as_str().unwrap() == "table_only" {
                    CommandListVisibility::TableOnly
                } else {
                    CommandListVisibility::Executable
                },
                "{id}"
            );
            assert_eq!(
                actual.labels.short_key,
                expected["short_label_key"].as_str().unwrap(),
                "{id}"
            );
            assert_eq!(
                actual.labels.long_key,
                expected["long_label_key"].as_str().unwrap(),
                "{id}"
            );
            assert_eq!(
                actual.labels.interpolation_index,
                expected
                    .get("label_index")
                    .and_then(toml::Value::as_integer)
                    .map(|value| value as u8),
                "{id}"
            );
            let expected_materialized = match actual.descriptor {
                RegistryDescriptor::Resolver(ResolverAction::OpenActive) => {
                    "core:OpenActionableTarget"
                }
                RegistryDescriptor::Resolver(ResolverAction::OpenInReferencePane) => {
                    "core:OpenActionableTargetInReferencePane"
                }
                _ => expected["descriptor"].as_str().unwrap(),
            };
            assert_eq!(
                materialized_oracle_identity(actual.descriptor.materialize(80)),
                expected_materialized,
                "materialized descriptor differs from its execution identity: {id}"
            );
        }
    }

    #[test]
    fn command_registry_oracle_locales_and_namespaces_resolve() {
        let oracle = command_registry_oracle();
        let root: toml::Value =
            toml::from_str(include_str!("tests/fixtures/command_registry.toml")).unwrap();
        let expected_namespaces = root["namespaces"].as_array().unwrap();
        let english: serde_yaml::Value =
            serde_yaml::from_str(include_str!("../../locales/en.yml")).unwrap();
        let german: serde_yaml::Value =
            serde_yaml::from_str(include_str!("../../locales/de.yml")).unwrap();
        assert_eq!(command_registry_namespaces().len(), 3);
        assert_eq!(expected_namespaces.len(), 3);
        for (actual, expected) in command_registry_namespaces()
            .iter()
            .zip(expected_namespaces)
        {
            let expected = expected.as_table().unwrap();
            assert_eq!(actual.namespace_id, expected["id"].as_str().unwrap());
            assert_eq!(
                actual.short_label_key,
                expected["short_label_key"].as_str().unwrap()
            );
            for locale in [&english, &german] {
                assert!(
                    locale_value(locale, actual.short_label_key)
                        .and_then(serde_yaml::Value::as_str)
                        .is_some()
                );
            }
        }
        for (id, expected) in &oracle {
            let expected = expected.as_table().unwrap();
            let actual = command_registry_entry(id).unwrap();
            assert_eq!(
                namespace_values(actual.namespace_path),
                oracle_strings(expected, "namespace_path"),
                "{id}"
            );
            for key in [actual.labels.short_key, actual.labels.long_key] {
                assert!(
                    locale_value(&english, key)
                        .and_then(serde_yaml::Value::as_str)
                        .is_some(),
                    "missing en {key}"
                );
                assert!(
                    locale_value(&german, key)
                        .and_then(serde_yaml::Value::as_str)
                        .is_some(),
                    "missing de {key}"
                );
            }
            if let Some(index) = actual.labels.interpolation_index {
                for (locale_name, locale) in [("en", &english), ("de", &german)] {
                    for key in [actual.labels.short_key, actual.labels.long_key] {
                        let template = locale_value(locale, key)
                            .and_then(serde_yaml::Value::as_str)
                            .unwrap();
                        assert!(
                            template.contains("%{index}"),
                            "indexed {locale_name} locale must retain interpolation in {key}: {id}"
                        );
                        assert!(
                            !template
                                .replace("%{index}", &index.to_string())
                                .contains("%{index}"),
                            "indexed {locale_name} locale must resolve interpolation in {key}: {id}"
                        );
                    }
                }
            }
        }
        assert_eq!(
            locale_value(&english, "commands.short.open_link_at_index")
                .and_then(serde_yaml::Value::as_str)
                .unwrap()
                .replace("%{index}", "1"),
            "Open Link 1"
        );
        assert_eq!(
            locale_value(&english, "commands.long.open_link_at_index")
                .and_then(serde_yaml::Value::as_str)
                .unwrap()
                .replace("%{index}", "1"),
            "Open link 1 in selected block"
        );
        assert_eq!(
            locale_value(&german, "commands.short.open_link_at_index")
                .and_then(serde_yaml::Value::as_str)
                .unwrap()
                .replace("%{index}", "1"),
            "Link 1 Öffnen"
        );
        assert_eq!(
            locale_value(&german, "commands.long.open_link_at_index")
                .and_then(serde_yaml::Value::as_str)
                .unwrap()
                .replace("%{index}", "1"),
            "Link 1 im ausgewählten Block öffnen"
        );
    }

    #[test]
    fn command_registry_oracle_sequences_and_unbound_set_match() {
        let oracle = command_registry_oracle();
        let expected_unbound = oracle
            .iter()
            .filter_map(|(id, value)| {
                value["intentionally_unbound"]
                    .as_bool()
                    .unwrap()
                    .then_some(id.as_str())
            })
            .collect::<HashSet<_>>();
        let actual_unbound = command_registry()
            .iter()
            .filter_map(|entry| entry.intentionally_unbound.then_some(entry.id))
            .collect::<HashSet<_>>();
        assert_eq!(actual_unbound, expected_unbound);
        for (id, expected) in &oracle {
            let expected = expected.as_table().unwrap();
            let actual = command_registry_entry(id).unwrap();
            assert_eq!(
                sequence_values(actual.standard_sequences),
                oracle_strings(expected, "standard_sequences"),
                "{id}"
            );
            assert_eq!(
                actual.intentionally_unbound,
                expected["intentionally_unbound"].as_bool().unwrap(),
                "{id}"
            );
        }
    }

    #[test]
    fn command_registry_unknown_id_is_non_panicking() {
        assert!(command_registry_entry("not_a_registered_command").is_none());
    }

    #[test]
    fn command_registry_table_open_descriptor_uses_context_width() {
        let entry =
            command_registry_entry("open_table_editor").expect("table editor opener is registered");
        assert_eq!(
            entry.descriptor.materialize(usize::MAX),
            ExecutableDescriptor::Core(Command::OpenTableEditor {
                available_width: u16::MAX
            })
        );
        assert_eq!(
            entry.descriptor.materialize(80),
            ExecutableDescriptor::Core(Command::OpenTableEditor {
                available_width: 80
            })
        );
    }
}
