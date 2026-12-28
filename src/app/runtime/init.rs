use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::core::commands::CommandExecutor;
use crate::core::config::AppConfig;
use crate::core::logging::LogLevel;
use crate::ui::autocomplete::PageLinkAutocompleteUiState;
use crate::ui::command_list::CommandListState;
use crate::ui::inline_images::InlineImageRenderCommand;
use crate::ui::keymap_config::{
    KeymapConfig, KeymapLoadReport, KeymapLoadStatus, KeymapStartupWarning,
};
use crate::ui::page_lifecycle_dialog::{
    DeletePageDialogState, MovePageToWorkspaceDialogState, RenamePageDialogState,
};
use crate::ui::quick_open::QuickOpenState;
use crate::ui::tui::Keymap;
use crate::ui::workspace_switcher::WorkspaceSwitcherState;

use super::key_debug_writer::KeyDebugWriter;
use super::state::AppRuntimeState;

pub(crate) struct RuntimeInit {
    pub(crate) state: AppRuntimeState,
    pub(crate) key_debug_writer: Option<KeyDebugWriter>,
    pub(crate) keymap: Keymap,
    pub(crate) quick_open: QuickOpenState,
    pub(crate) command_list: CommandListState,
    pub(crate) workspace_switcher: WorkspaceSwitcherState,
    pub(crate) rename_page_dialog: RenamePageDialogState,
    pub(crate) delete_page_dialog: DeletePageDialogState,
    pub(crate) move_page_dialog: MovePageToWorkspaceDialogState,
    pub(crate) autocomplete_ui: PageLinkAutocompleteUiState,
    pub(crate) pending_workspace_switch: Option<PathBuf>,
    pub(crate) pending_alt_escape: Option<Instant>,
    pub(crate) alt_escape_timeout: Duration,
    pub(crate) last_inline_image_commands: Vec<InlineImageRenderCommand>,
}

pub(crate) fn initialize_runtime(
    config: &AppConfig,
    base_visual_config: crate::core::config::VisualConfig,
    workspace_dir: &Path,
    executor: &mut CommandExecutor,
    workspace_ready: bool,
) -> RuntimeInit {
    let state = AppRuntimeState::new_with_workspace_watch(
        config,
        base_visual_config,
        workspace_dir,
        executor,
        workspace_ready,
    );

    let key_debug_writer = if std::env::var("SINOTA_KEY_DEBUG").is_ok() {
        let key_debug_path = std::env::var("SINOTA_KEY_DEBUG_FILE")
            .unwrap_or_else(|_| "/tmp/sinota-key-debug.log".to_string());
        Some(KeyDebugWriter::new(key_debug_path))
    } else {
        None
    };

    let (keymap_config, keymap_report) = KeymapConfig::load_with_report();
    let keymap = Keymap::from_config(&keymap_config);
    match keymap_report.status {
        KeymapLoadStatus::Loaded => {
            crate::log_event!(
                LogLevel::Info,
                "KEYMAP_LOAD",
                "path" => keymap_report.path.display(),
                "status" => "loaded",
                "base" => keymap_report.base
            );
        }
        KeymapLoadStatus::Missing => {
            crate::log_event!(
                LogLevel::Info,
                "KEYMAP_LOAD",
                "path" => keymap_report.path.display(),
                "status" => "missing",
                "base" => keymap_report.base
            );
        }
        KeymapLoadStatus::ReadError => {
            crate::log_event!(
                LogLevel::Warn,
                "KEYMAP_LOAD",
                "path" => keymap_report.path.display(),
                "status" => "read_error",
                "base" => keymap_report.base
            );
        }
        KeymapLoadStatus::ParseError => {
            crate::log_event!(
                LogLevel::Warn,
                "KEYMAP_LOAD",
                "path" => keymap_report.path.display(),
                "status" => "parse_error",
                "base" => keymap_report.base
            );
        }
    }
    surface_keymap_startup_warning(executor, &keymap_report, &keymap);

    let mut quick_open = QuickOpenState::with_tasks(
        config.editor.quick_open_max_results,
        config.tasks.enabled,
        config.tasks.page_title.clone(),
    );
    if workspace_ready {
        quick_open.restore_workspace_ui_state(workspace_dir);
    }

    RuntimeInit {
        state,
        key_debug_writer,
        keymap,
        quick_open,
        command_list: CommandListState::new(),
        workspace_switcher: WorkspaceSwitcherState::new(),
        rename_page_dialog: RenamePageDialogState::new(),
        delete_page_dialog: DeletePageDialogState::new(),
        move_page_dialog: MovePageToWorkspaceDialogState::new(),
        autocomplete_ui: PageLinkAutocompleteUiState::new(),
        pending_workspace_switch: None,
        pending_alt_escape: None,
        alt_escape_timeout: Duration::from_millis(150),
        last_inline_image_commands: Vec::new(),
    }
}

fn surface_keymap_startup_warning(
    executor: &mut CommandExecutor,
    report: &KeymapLoadReport,
    keymap: &Keymap,
) {
    let mut messages: Vec<String> = report
        .warnings
        .iter()
        .chain(keymap.startup_warnings().iter())
        .map(format_keymap_startup_warning)
        .collect();

    if messages.is_empty() {
        return;
    }

    let primary = messages.remove(0);
    let message = if messages.is_empty() {
        primary
    } else {
        rust_i18n::t!(
            "keymap.alert.additional_warnings",
            message = primary,
            count = messages.len()
        )
        .to_string()
    };
    match executor.status_alert() {
        Some(alert) if alert.level == crate::core::commands::StatusAlertLevel::Error => (),
        Some(alert) => {
            let combined = format!("{}\n{message}", alert.message);
            executor.set_status_warning(combined);
        }
        None => executor.set_status_warning(message),
    }
}

fn format_keymap_startup_warning(warning: &KeymapStartupWarning) -> String {
    match warning {
        KeymapStartupWarning::ReadError { path, error } => rust_i18n::t!(
            "keymap.alert.read_error",
            path = path.display().to_string(),
            error = error
        )
        .to_string(),
        KeymapStartupWarning::ParseError { path, error } => rust_i18n::t!(
            "keymap.alert.parse_error",
            path = path.display().to_string(),
            error = error
        )
        .to_string(),
        KeymapStartupWarning::InvalidCommandEntry { command_id, reason } => rust_i18n::t!(
            "keymap.alert.invalid_command_entry",
            command_id = command_id,
            reason = reason
        )
        .to_string(),
        KeymapStartupWarning::ConflictingCommandEntry {
            command_ids,
            normalized_sequence,
            relationship,
            overlapping_context,
            reason,
        } => rust_i18n::t!(
            "keymap.alert.conflicting_command_entry",
            command_id = format!(
                "{}; sequence={normalized_sequence}; relationship={relationship:?}; context={overlapping_context}; reason={reason:?}",
                command_ids.join(", ")
            )
        )
        .to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::index::LinkIndex;
    use crate::core::workspace_ui_state::WorkspaceUiState;
    use std::cell::RefCell;
    use std::path::Path;
    use std::rc::Rc;

    #[test]
    fn startup_warning_sets_status_alert_with_suppressed_count() {
        let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
        let report = KeymapLoadReport {
            path: PathBuf::from("/tmp/keymap.toml"),
            status: KeymapLoadStatus::Loaded,
            base: "standard",
            warnings: vec![KeymapStartupWarning::InvalidCommandEntry {
                command_id: "copy_code_block_to_clipboard".to_string(),
                reason: "duplicate key".to_string(),
            }],
        };
        let config = KeymapConfig {
            warnings: vec![KeymapStartupWarning::ConflictingCommandEntry {
                command_ids: vec!["follow_link".to_string(), "open_help".to_string()],
                normalized_sequence: "Ctrl+K g".to_string(),
                relationship: crate::ui::keymap_config::KeymapConflictRelationship::StrictPrefix,
                overlapping_context: "mode=select; view=single".to_string(),
                reason: crate::ui::keymap_config::KeymapConflictReason::UserConflictSet,
            }],
            ..KeymapConfig::default()
        };
        let keymap = Keymap::from_config(&config);

        surface_keymap_startup_warning(&mut executor, &report, &keymap);

        let alert = executor.status_alert().expect("warning should be set");
        assert_eq!(
            alert.level,
            crate::core::commands::StatusAlertLevel::Warning
        );
        assert!(alert.message.contains("copy_code_block_to_clipboard"));
        assert!(alert.message.contains('1'));
    }

    #[test]
    fn pck5_conflicting_warning_alert_includes_structured_evidence() {
        let warning = KeymapStartupWarning::ConflictingCommandEntry {
            command_ids: vec!["open_help".to_string(), "open_quick_open".to_string()],
            normalized_sequence: "Ctrl+K g".to_string(),
            relationship: crate::ui::keymap_config::KeymapConflictRelationship::StrictPrefix,
            overlapping_context: "mode=edit; view=single".to_string(),
            reason: crate::ui::keymap_config::KeymapConflictReason::UserConflictsWithBuiltIn,
        };

        let message = format_keymap_startup_warning(&warning);

        assert!(message.contains("open_help, open_quick_open"));
        assert!(message.contains("sequence=Ctrl+K g"));
        assert!(message.contains("relationship=StrictPrefix"));
        assert!(message.contains("context=mode=edit; view=single"));
        assert!(message.contains("reason=UserConflictsWithBuiltIn"));
    }

    #[test]
    fn startup_warning_does_not_override_existing_alert() {
        let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
        executor.set_status_error("existing".to_string());
        let report = KeymapLoadReport {
            path: PathBuf::from("/tmp/keymap.toml"),
            status: KeymapLoadStatus::ParseError,
            base: "standard",
            warnings: vec![KeymapStartupWarning::ParseError {
                path: PathBuf::from("/tmp/keymap.toml"),
                error: "bad toml".to_string(),
            }],
        };

        surface_keymap_startup_warning(&mut executor, &report, &Keymap::arrow_first());

        let alert = executor
            .status_alert()
            .expect("existing alert should remain");
        assert_eq!(alert.message, "existing");
    }

    fn parse_warning_report() -> KeymapLoadReport {
        KeymapLoadReport {
            path: PathBuf::from("/tmp/keymap.toml"),
            status: KeymapLoadStatus::ParseError,
            base: "standard",
            warnings: vec![KeymapStartupWarning::ParseError {
                path: PathBuf::from("/tmp/keymap.toml"),
                error: "bad toml".into(),
            }],
        }
    }

    #[test]
    fn startup_keymap_warning_appends_to_locale_and_theme() {
        let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
        executor.set_status_warning("locale warning\ntheme warning".into());
        surface_keymap_startup_warning(
            &mut executor,
            &parse_warning_report(),
            &Keymap::arrow_first(),
        );
        let alert = executor.status_alert().unwrap();
        assert!(alert.message.starts_with("locale warning\ntheme warning\n"));
        assert!(alert.message.contains("keymap.toml"));
    }

    #[test]
    fn startup_keymap_warning_appends_to_theme_without_locale() {
        let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
        executor.set_status_warning("theme warning".into());
        surface_keymap_startup_warning(
            &mut executor,
            &parse_warning_report(),
            &Keymap::arrow_first(),
        );
        let alert = executor.status_alert().unwrap();
        assert!(alert.message.starts_with("theme warning\n"));
        assert!(alert.message.contains("keymap.toml"));
    }

    #[test]
    fn startup_keymap_warning_preserves_error() {
        let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
        executor.set_status_error("Git conflict".into());
        surface_keymap_startup_warning(
            &mut executor,
            &parse_warning_report(),
            &Keymap::arrow_first(),
        );
        let alert = executor.status_alert().unwrap();
        assert_eq!(alert.level, crate::core::commands::StatusAlertLevel::Error);
        assert_eq!(alert.message, "Git conflict");
    }

    #[test]
    fn initialize_runtime_restores_quick_open_ui_state_for_workspace() {
        let temp_dir = tempfile::tempdir().unwrap();
        let workspace_dir = temp_dir.path();
        let mut persisted = WorkspaceUiState::default();
        persisted
            .quick_open_pinned_pages
            .push(crate::core::document::PageKey::from_name("Alpha"));
        persisted
            .quick_open_recent_targets
            .push(crate::core::workspace_ui_state::RecentTarget::TasksOverview);
        std::fs::create_dir(workspace_dir.join(".sinota")).unwrap();
        persisted.save(workspace_dir).unwrap();

        let config =
            AppConfig::load_from_path(Path::new("/tmp/sinota-test-runtime-init-nonexistent.toml"));
        let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

        let runtime = initialize_runtime(
            &config,
            config.visual.clone(),
            workspace_dir,
            &mut executor,
            true,
        );

        assert_eq!(
            runtime.quick_open.pinned_pages(),
            &[crate::core::document::PageKey::from_name("Alpha")]
        );
        assert_eq!(
            runtime.quick_open.recent_targets(),
            &[crate::core::workspace_ui_state::RecentTarget::TasksOverview]
        );
    }
}
