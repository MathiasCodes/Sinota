use std::cell::RefCell;
use std::io::stdout;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use crossterm::{execute, terminal::SetTitle};

use crate::app::entry_helpers::{CliRequest, apply_cli_request, create_executor_from_document};
use crate::core::commands::{Command, CommandExecutor};
use crate::core::config::{
    AppConfig, ConfigLoadStatus, ThemeConfig, ThemeLoadStatus, resolve_theme_config_path,
};
use crate::core::i18n;
use crate::core::index::LinkIndex;
use crate::core::journal::format_journal_filename;
use crate::core::logging::{LogLevel, delete_log_file, init_log_level, init_log_path};
use crate::core::persistence::{ensure_workspace_dir, holds_page_file, save_page};
use crate::core::workspace_state::{
    WorkspaceState, default_workspace_dir, get_workspace_state_path, resolve_workspace_dir,
    workspace_name,
};

pub(crate) struct StartupContext {
    pub(crate) config: AppConfig,
    pub(crate) base_visual_config: crate::core::config::VisualConfig,
    pub(crate) workspace_state: WorkspaceState,
    pub(crate) workspace_state_path: PathBuf,
    pub(crate) workspace_dir: PathBuf,
    pub(crate) workspace_ready: bool,
    /// Refusal message of a workspace with a newer or unreadable format
    /// marker; shown inline in the startup workspace switcher.
    pub(crate) format_refusal_message: Option<String>,
    /// `last_opened` without page files; the startup workspace switcher asks
    /// before it is created anew.
    pub(crate) missing_workspace: Option<PathBuf>,
    pub(crate) link_index: Rc<RefCell<LinkIndex>>,
    pub(crate) executor: CommandExecutor,
    pub(crate) git_startup_state: crate::app::workspace_open::StartupGitState,
    pub(crate) recovered_conflicts: Vec<crate::core::reload::ResolvedConflict>,
    pub(crate) recovery_fallbacks: crate::core::persistence::RecoveryFallbacks,
    pub(crate) startup_timings: crate::app::startup_timing::StartupTimings,
}

struct LocaleStartupWarning {
    rejected_language: String,
    message: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ThemeStartupWarning {
    InvalidThemeFileValue { value: String },
    MissingConfiguredThemeFile { path: PathBuf },
    ReadError { path: PathBuf, error: String },
    ParseError { path: PathBuf, error: String },
}

pub(crate) fn initialize_startup_context(
    cli_request: CliRequest,
    process_start: std::time::Instant,
) -> StartupContext {
    let mut startup_timings = crate::app::startup_timing::StartupTimings::new(process_start);
    let (base_config, config_report) = AppConfig::load_with_report();
    if config_report.status == ConfigLoadStatus::ParseError {
        eprintln!("Error: Failed to parse configuration file:");
        eprintln!("  File: {}", config_report.path.display());
        eprintln!();
        if let Some(error_msg) = &config_report.error_message {
            eprintln!("Parse error:");
            eprintln!("  {}", error_msg);
            eprintln!();
        }
        eprintln!("Please fix the syntax errors in the configuration file and try again.");
        eprintln!();
        eprintln!("Common issues:");
        eprintln!("  - Missing required fields in array-of-tables sections");
        eprintln!("  - Missing quotes around string values");
        eprintln!("  - Invalid section headers (must be [section.name])");
        eprintln!("  - Incorrect data types (e.g., string instead of number)");
        eprintln!();
        eprintln!("You can validate TOML syntax at: https://www.toml-lint.com/");
        std::process::exit(1);
    }

    let mut config = apply_cli_request(base_config, cli_request);
    let log_level = cli_request.log_level;
    let locale_warning = normalize_effective_locale(&mut config);
    let ignored_link_scheme_keys = config.resolve_link_schemes();
    startup_timings.mark(crate::app::startup_progress::Stage::Workspace);
    crate::app::startup_progress::emit(
        crate::app::startup_progress::Stage::Workspace,
        &config.locale.language,
    );
    let StartupWorkspace {
        state: workspace_state,
        dir: mut workspace_dir,
        state_path: workspace_state_path,
        ready: mut workspace_ready,
        refusal: mut format_refusal,
        missing: missing_workspace,
    } = resolve_and_prepare_workspace_dir(&config);
    let base_visual_config = config.visual.clone();

    if workspace_ready {
        init_title_and_logging(
            &workspace_dir,
            log_level,
            config_report.status,
            &config_report.path,
        );
    } else {
        init_log_level(log_level);
    }
    if let Some(warning) = &locale_warning {
        crate::log_event!(
            LogLevel::Warn,
            "I18N_UNSUPPORTED_LOCALE",
            "rejected" => warning.rejected_language,
            "effective" => "en"
        );
    }
    if !ignored_link_scheme_keys.is_empty() {
        crate::log_event!(
            LogLevel::Warn,
            "CONFIG_INVALID_LINK_SCHEMES",
            "keys" => format_link_scheme_keys(&ignored_link_scheme_keys)
        );
    }
    let theme_startup_warning = load_startup_theme(&mut config);
    initialize_i18n(&config);
    let prepared = if workspace_ready {
        prepare_workspace_open_or_exit(&workspace_dir, &config, &mut startup_timings)
    } else {
        Ok(empty_workspace_open())
    };
    let workspace_open = match prepared {
        Ok(preparation) => preparation,
        Err(refusal) => {
            // Startup Git brought in a newer or unreadable marker: fall back
            // to startup selection without a workspace (spec 97 section 2.6).
            workspace_ready = false;
            workspace_dir = placeholder_workspace_dir();
            format_refusal = Some(refusal);
            abandon_refused_workspace(crate::core::logging::clear_log_path);
            empty_workspace_open()
        }
    };
    let document = workspace_open.document;
    startup_timings.set_pages(document.pages().count());

    let link_index = Rc::new(RefCell::new(LinkIndex::new()));

    startup_timings.mark(crate::app::startup_progress::Stage::Editor);
    let mut executor =
        crate::app::startup_progress::prepare_editor(&config.locale.language, || {
            create_executor_from_document(
                document,
                Rc::clone(&link_index),
                config.editor.coalesce_window_ms,
            )
        });
    executor.set_backlinks_sort_order(config.visual.backlinks.sort_order);
    executor.set_max_loaded_days(config.editor.max_loaded_days);
    executor.set_auto_indent_after_heading_enter(config.editor.auto_indent_after_heading_enter);
    executor.set_task_status_auto_fold(config.editor.task_status_auto_fold);
    executor.set_smart_quotes(config.editor.smart_quotes);
    executor.set_persistence_context(workspace_dir.clone(), config.persistence.clone());
    executor.set_tasks_config(config.tasks.clone());
    executor.set_link_schemes(config.visual.link_schemes.clone());
    executor.set_callouts_config(
        config.visual.callouts.clone(),
        &config.visual.standard_bullet,
    );
    executor.set_list_bullets(
        &config.visual.standard_bullet,
        &config.visual.collapsed_bullet,
    );
    surface_startup_config_warnings(
        &mut executor,
        locale_warning
            .as_ref()
            .map(|warning| warning.message.as_str()),
        theme_startup_warning.as_ref(),
        &ignored_link_scheme_keys,
    );

    // Set conflict alert if detected at startup (spec 85 section 10)
    if let Some(conflict_state) = &workspace_open.git_startup_state.conflict_state {
        let i18n_key = format!("git.alert.{}", conflict_state.i18n_key_suffix());
        let localized_message = rust_i18n::t!(&i18n_key);
        surface_conflict_startup_error(&mut executor, localized_message.to_string());
    }
    if workspace_open.retained_stash_recovery_report.is_some() {
        prepare_for_retained_stash_startup_error(&mut executor);
    }
    crate::app::workspace_open::surface_retained_stash_recovery_report(
        &mut executor,
        workspace_open.retained_stash_recovery_report.as_ref(),
    );

    if workspace_ready {
        initialize_startup_mode(&mut executor, &workspace_dir, &config);
    }

    StartupContext {
        config,
        base_visual_config,
        workspace_state,
        workspace_state_path,
        workspace_dir,
        workspace_ready,
        format_refusal_message: format_refusal.map(|refusal| refusal.message()),
        missing_workspace,
        link_index,
        executor,
        git_startup_state: workspace_open.git_startup_state,
        recovered_conflicts: workspace_open.recovered_conflicts,
        recovery_fallbacks: workspace_open.recovery_fallbacks,
        startup_timings,
    }
}

/// Returns startup to the state of startup selection: no file logging into
/// the refused workspace and the default terminal title.
fn abandon_refused_workspace(clear_log: impl FnOnce()) {
    clear_log();
    let _ = execute!(stdout(), SetTitle("Sinota"));
}

fn empty_workspace_open() -> crate::app::workspace_open::WorkspaceOpenPreparation {
    crate::app::workspace_open::WorkspaceOpenPreparation {
        document: crate::core::document::Document::new(),
        git_startup_state: crate::app::workspace_open::StartupGitState::default(),
        retained_stash_recovery_report: None,
        recovered_conflicts: Vec::new(),
        recovery_fallbacks: Default::default(),
    }
}

fn prepare_workspace_open_or_exit(
    workspace_dir: &Path,
    config: &AppConfig,
    startup_timings: &mut crate::app::startup_timing::StartupTimings,
) -> Result<
    crate::app::workspace_open::WorkspaceOpenPreparation,
    crate::core::workspace_format::FormatRefusal,
> {
    match crate::app::workspace_open::prepare_workspace_open_with_progress(
        workspace_dir,
        config,
        |stage| {
            startup_timings.mark(stage);
            crate::app::startup_progress::emit(stage, &config.locale.language);
        },
    ) {
        Ok(preparation) => Ok(preparation),
        Err(crate::app::workspace_open::WorkspaceOpenError::FormatRefused(refusal)) => Err(refusal),
        Err(crate::app::workspace_open::WorkspaceOpenError::InvalidMountConfig(error)) => {
            eprintln!("Error: Invalid workspace mount configuration.");
            eprintln!(
                "  File: {}",
                workspace_dir.join(".sinota/mounts.toml").display()
            );
            eprintln!();
            eprintln!("Details:");
            eprintln!("  {}", error);
            eprintln!();
            eprintln!("Please fix mounts.toml and restart Sinota.");
            std::process::exit(1);
        }
        Err(crate::app::workspace_open::WorkspaceOpenError::DocumentLoad(error)) => {
            eprintln!("Error: Could not load document: {}", error);
            std::process::exit(1);
        }
    }
}

fn load_startup_theme(config: &mut AppConfig) -> Option<ThemeStartupWarning> {
    let resolution = resolve_theme_config_path(config);
    let mut startup_warning = None;
    if let Some(invalid_value) = &resolution.invalid_value {
        eprintln!(
            "Warning: Invalid theme.file '{}'; falling back to theme.toml",
            invalid_value
        );
        startup_warning = Some(ThemeStartupWarning::InvalidThemeFileValue {
            value: invalid_value.clone(),
        });
    }

    let (theme, report) = ThemeConfig::load_from_path_with_report(&resolution.path);
    match report.status {
        ThemeLoadStatus::Loaded => {
            theme.apply_to(&mut config.visual);
            crate::log_event!(
                LogLevel::Info,
                "THEME_LOAD",
                "path" => report.path.display(),
                "status" => "loaded"
            );
        }
        ThemeLoadStatus::Missing => {
            if should_warn_for_missing_startup_theme(config, &resolution) {
                eprintln!(
                    "Warning: Theme file '{}' does not exist; using config/default colors only",
                    report.path.display()
                );
                startup_warning = Some(ThemeStartupWarning::MissingConfiguredThemeFile {
                    path: report.path.clone(),
                });
            }
            crate::log_event!(
                LogLevel::Info,
                "THEME_LOAD",
                "path" => report.path.display(),
                "status" => "missing"
            );
        }
        ThemeLoadStatus::ReadError => {
            if let Some(error_message) = &report.error_message {
                eprintln!(
                    "Warning: Could not read theme file '{}': {}",
                    report.path.display(),
                    error_message
                );
                startup_warning = Some(ThemeStartupWarning::ReadError {
                    path: report.path.clone(),
                    error: error_message.clone(),
                });
            }
            crate::log_event!(
                LogLevel::Warn,
                "THEME_LOAD",
                "path" => report.path.display(),
                "status" => "read_error"
            );
        }
        ThemeLoadStatus::ParseError => {
            if let Some(error_message) = &report.error_message {
                eprintln!(
                    "Warning: Failed to parse theme file '{}': {}",
                    report.path.display(),
                    error_message
                );
                startup_warning = Some(ThemeStartupWarning::ParseError {
                    path: report.path.clone(),
                    error: error_message.clone(),
                });
            }
            crate::log_event!(
                LogLevel::Warn,
                "THEME_LOAD",
                "path" => report.path.display(),
                "status" => "parse_error"
            );
        }
    }

    startup_warning
}

fn surface_startup_config_warnings(
    executor: &mut CommandExecutor,
    locale_warning: Option<&str>,
    theme_warning: Option<&ThemeStartupWarning>,
    ignored_link_scheme_keys: &[String],
) {
    let mut messages = Vec::new();
    if let Some(warning) = locale_warning {
        messages.push(warning.to_owned());
    }
    if let Some(warning) = theme_warning {
        messages.push(format_theme_startup_warning(warning));
    }
    if !ignored_link_scheme_keys.is_empty() {
        messages.push(
            rust_i18n::t!(
                "config.alert.invalid_link_schemes",
                keys = format_link_scheme_keys(ignored_link_scheme_keys)
            )
            .to_string(),
        );
    }
    if messages.is_empty() || executor.status_alert().is_some() {
        return;
    }

    executor.set_status_warning(messages.join("\n"));
}

fn normalize_effective_locale(config: &mut AppConfig) -> Option<LocaleStartupWarning> {
    let rejected_language = config.locale.language.clone();
    let (language, warning) = i18n::effective_locale(&rejected_language);
    config.locale.language = language.to_string();
    warning.map(|message| LocaleStartupWarning {
        rejected_language,
        message,
    })
}

fn format_link_scheme_keys(keys: &[String]) -> String {
    keys.iter()
        .map(|key| format!("'{key}'"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn surface_conflict_startup_error(executor: &mut CommandExecutor, message: String) {
    executor.set_status_error(message);
}

fn prepare_for_retained_stash_startup_error(executor: &mut CommandExecutor) {
    if executor
        .status_alert()
        .is_some_and(|alert| alert.level == crate::core::commands::StatusAlertLevel::Warning)
    {
        executor.clear_status_alert();
    }
}

fn format_theme_startup_warning(warning: &ThemeStartupWarning) -> String {
    match warning {
        ThemeStartupWarning::InvalidThemeFileValue { value } => {
            rust_i18n::t!("theme.alert.invalid_file_value", value = value).to_string()
        }
        ThemeStartupWarning::MissingConfiguredThemeFile { path } => rust_i18n::t!(
            "theme.alert.missing_file",
            path = path.display().to_string()
        )
        .to_string(),
        ThemeStartupWarning::ReadError { path, error } => rust_i18n::t!(
            "theme.alert.read_error",
            path = path.display().to_string(),
            error = error
        )
        .to_string(),
        ThemeStartupWarning::ParseError { path, error } => rust_i18n::t!(
            "theme.alert.parse_error",
            path = path.display().to_string(),
            error = error
        )
        .to_string(),
    }
}

fn should_warn_for_missing_startup_theme(
    config: &AppConfig,
    resolution: &crate::core::config::ThemePathResolution,
) -> bool {
    resolution.invalid_value.is_none()
        && resolution.file_name != "theme.toml"
        && config.theme.file == resolution.file_name
}

struct StartupWorkspace {
    state: WorkspaceState,
    dir: PathBuf,
    state_path: PathBuf,
    ready: bool,
    /// Set when the `last_opened` workspace was refused by its format marker.
    refusal: Option<crate::core::workspace_format::FormatRefusal>,
    /// Set when the `last_opened` workspace holds no page file.
    missing: Option<PathBuf>,
}

fn resolve_and_prepare_workspace_dir(config: &AppConfig) -> StartupWorkspace {
    prepare_startup_workspace(config, get_workspace_state_path())
}

fn prepare_startup_workspace(
    config: &AppConfig,
    workspace_state_path: PathBuf,
) -> StartupWorkspace {
    prepare_startup_workspace_with_fallback(config, workspace_state_path, PathBuf::from("./sinota"))
}

fn prepare_startup_workspace_with_fallback(
    config: &AppConfig,
    workspace_state_path: PathBuf,
    fallback: PathBuf,
) -> StartupWorkspace {
    let mut workspace_state = WorkspaceState::load_from_path(&workspace_state_path);
    if should_prompt_for_workspace_on_startup(&workspace_state) {
        return StartupWorkspace {
            state: workspace_state,
            dir: placeholder_workspace_dir(),
            state_path: workspace_state_path,
            ready: false,
            refusal: None,
            missing: None,
        };
    }

    let resolved_workspace_dir = resolve_workspace_dir(&workspace_state);
    // Before anything is created or written (spec 97 section 2.6).
    if let Some(refusal) = crate::core::workspace_format::check_marker(&resolved_workspace_dir) {
        return StartupWorkspace {
            state: workspace_state,
            dir: placeholder_workspace_dir(),
            state_path: workspace_state_path,
            ready: false,
            refusal: Some(refusal),
            missing: None,
        };
    }
    // Its drive is probably disconnected (spec 97 section 4 step 5).
    if !holds_page_file(&resolved_workspace_dir, &config.persistence) {
        return StartupWorkspace {
            state: workspace_state,
            dir: placeholder_workspace_dir(),
            state_path: workspace_state_path,
            ready: false,
            refusal: None,
            missing: Some(resolved_workspace_dir),
        };
    }
    let workspace_dir = match ensure_workspace_dir(&resolved_workspace_dir, config) {
        Ok(dir) => dir,
        Err(e) => {
            eprintln!(
                "Warning: Could not create workspace directory '{}': {}",
                resolved_workspace_dir.display(),
                e
            );
            if let Some(refusal) = crate::core::workspace_format::check_marker(&fallback) {
                return StartupWorkspace {
                    state: workspace_state,
                    dir: placeholder_workspace_dir(),
                    state_path: workspace_state_path,
                    ready: false,
                    refusal: Some(refusal),
                    missing: None,
                };
            }
            match ensure_workspace_dir(&fallback, config) {
                Ok(dir) => dir,
                Err(err) => {
                    eprintln!(
                        "Warning: Could not create fallback workspace directory '{}': {}",
                        fallback.display(),
                        err
                    );
                    fallback
                }
            }
        }
    };

    workspace_state.record_opened(&workspace_dir);
    if let Err(e) = workspace_state.save_to_path(&workspace_state_path) {
        eprintln!("Warning: Could not save workspace state: {}", e);
    }

    StartupWorkspace {
        state: workspace_state,
        dir: workspace_dir,
        state_path: workspace_state_path,
        ready: true,
        refusal: None,
        missing: None,
    }
}

fn should_prompt_for_workspace_on_startup(state: &WorkspaceState) -> bool {
    state.last_opened.is_none()
}

fn placeholder_workspace_dir() -> PathBuf {
    std::env::current_dir().unwrap_or_else(|_| default_workspace_dir())
}

fn init_title_and_logging(
    workspace_dir: &Path,
    log_level: LogLevel,
    config_status: ConfigLoadStatus,
    config_path: &Path,
) {
    let title = format!("{} - Sinota", workspace_name(workspace_dir));
    let _ = execute!(stdout(), SetTitle(title));

    let log_dir = workspace_dir.join(".sinota").join("log");
    if let Err(e) = std::fs::create_dir_all(&log_dir) {
        eprintln!("Warning: Could not create log directory: {}", e);
    }
    init_log_path(log_dir.join("sinota.log"));
    init_log_level(log_level);
    delete_log_file();

    crate::log_event!(
        LogLevel::Debug,
        "STARTUP",
        "log_level" => format!("{:?}", log_level),
        "workspace" => workspace_dir.display()
    );

    match config_status {
        ConfigLoadStatus::Loaded => {
            crate::log_event!(
                LogLevel::Info,
                "CONFIG_LOAD",
                "path" => config_path.display(),
                "status" => "loaded"
            );
        }
        ConfigLoadStatus::Missing => {
            crate::log_event!(
                LogLevel::Info,
                "CONFIG_LOAD",
                "path" => config_path.display(),
                "status" => "missing"
            );
        }
        ConfigLoadStatus::ReadError => {
            crate::log_event!(
                LogLevel::Warn,
                "CONFIG_LOAD",
                "path" => config_path.display(),
                "status" => "read_error"
            );
        }
        ConfigLoadStatus::ParseError => {
            unreachable!("ParseError should have caused early exit");
        }
    }
}

fn initialize_i18n(config: &AppConfig) {
    i18n::init_i18n(&config.locale.language);
    crate::log_event!(
        LogLevel::Debug,
        "I18N_INIT",
        "language" => &config.locale.language,
        "active_locale" => i18n::current_locale()
    );
}

pub(crate) fn initialize_startup_mode(
    executor: &mut CommandExecutor,
    workspace_dir: &Path,
    config: &AppConfig,
) {
    use chrono::Local;

    let today = Local::now().date_naive();
    let open_today_result = executor.execute(Command::OpenTodayJournal);
    let toggle_stream_result = executor.execute(Command::ToggleJournalStream);

    if open_today_result.shared_document_mutation == Some(true)
        || toggle_stream_result.shared_document_mutation == Some(true)
    {
        let today_page_name = format_journal_filename(today);
        let today_page_key = crate::core::document::PageKey::from_name(&today_page_name);
        // A conflicted page stays dirty; it is never marked clean unsaved.
        if save_page(
            &mut executor.document,
            &today_page_key,
            workspace_dir,
            config,
        )
        .is_ok_and(|report| report.conflicts.is_empty())
        {
            executor.document.mark_page_clean(&today_page_key);
        }
    }

    let _ = executor.execute(Command::EnterSelectionMode);
    let _ = executor.execute(Command::ClearSelection);
}

#[cfg(test)]
mod tests {
    use super::prepare_startup_workspace;
    use crate::app::bootstrap::{
        ThemeStartupWarning, format_theme_startup_warning, initialize_startup_mode,
        normalize_effective_locale, prepare_for_retained_stash_startup_error,
        should_prompt_for_workspace_on_startup, should_warn_for_missing_startup_theme,
        surface_conflict_startup_error, surface_startup_config_warnings,
    };
    use crate::app::entry_helpers::create_executor_from_document;
    use crate::core::commands::CommandExecutor;
    use crate::core::config::{AppConfig, ThemePathResolution};
    use crate::core::document::{Document, PageKey};
    use crate::core::index::LinkIndex;
    use crate::core::journal::format_journal_filename;
    use crate::core::persistence::{load_document, recover_dirty_pages, write_recovery_artifact};
    use crate::core::workspace_format::{marker_path, snapshot_tree};
    use crate::core::workspace_state::WorkspaceState;
    use std::cell::RefCell;
    use std::path::Path;
    use std::path::PathBuf;
    use std::rc::Rc;

    #[test]
    fn missing_default_theme_does_not_warn() {
        let config = AppConfig::default();
        let resolution = ThemePathResolution {
            path: PathBuf::from("/tmp/theme.toml"),
            file_name: "theme.toml".to_string(),
            invalid_value: None,
        };

        assert!(!should_warn_for_missing_startup_theme(&config, &resolution));
    }

    #[test]
    fn missing_explicit_theme_file_warns() {
        let mut config = AppConfig::default();
        config.theme.file = "theme.slate-sky.toml".to_string();
        let resolution = ThemePathResolution {
            path: PathBuf::from("/tmp/theme.slate-sky.toml"),
            file_name: "theme.slate-sky.toml".to_string(),
            invalid_value: None,
        };

        assert!(should_warn_for_missing_startup_theme(&config, &resolution));
    }

    #[test]
    fn invalid_theme_file_value_does_not_trigger_missing_file_warning() {
        let mut config = AppConfig::default();
        config.theme.file = "../theme.toml".to_string();
        let resolution = ThemePathResolution {
            path: PathBuf::from("/tmp/theme.toml"),
            file_name: "theme.toml".to_string(),
            invalid_value: Some("../theme.toml".to_string()),
        };

        assert!(!should_warn_for_missing_startup_theme(&config, &resolution));
    }

    #[test]
    fn theme_startup_warning_sets_status_alert() {
        let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

        surface_startup_config_warnings(
            &mut executor,
            None,
            Some(&ThemeStartupWarning::MissingConfiguredThemeFile {
                path: PathBuf::from("/tmp/theme.orange.toml"),
            }),
            &[],
        );

        let alert = executor.status_alert().expect("warning should be set");
        assert_eq!(
            alert.level,
            crate::core::commands::StatusAlertLevel::Warning
        );
        assert!(alert.message.contains("theme.orange.toml"));
    }

    #[test]
    fn theme_startup_warning_does_not_override_existing_alert() {
        let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
        executor.set_status_error("existing".to_string());

        surface_startup_config_warnings(
            &mut executor,
            None,
            Some(&ThemeStartupWarning::InvalidThemeFileValue {
                value: "../theme.toml".to_string(),
            }),
            &[],
        );

        let alert = executor
            .status_alert()
            .expect("existing alert should remain");
        assert_eq!(alert.message, "existing");
    }

    #[test]
    fn format_theme_startup_warning_includes_context() {
        let message = format_theme_startup_warning(&ThemeStartupWarning::ReadError {
            path: PathBuf::from("/tmp/theme.toml"),
            error: "permission denied".to_string(),
        });

        assert!(message.contains("theme.toml"));
        assert!(message.contains("permission denied"));
    }

    #[test]
    fn startup_unsupported_locale_surfaces_warning_and_uses_english() {
        let mut config = AppConfig::default();
        config.locale.language = "fr".into();
        let warning = normalize_effective_locale(&mut config);
        assert_eq!(config.locale.language, "en");
        let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
        surface_startup_config_warnings(
            &mut executor,
            warning.as_ref().map(|warning| warning.message.as_str()),
            None,
            &[],
        );
        let alert = executor.status_alert().expect("alert should be present");
        assert_eq!(
            alert.level,
            crate::core::commands::StatusAlertLevel::Warning
        );
        assert!(alert.message.contains("fr"));
        assert!(alert.message.contains("en"));
    }

    #[test]
    fn startup_supported_locale_has_no_warning() {
        for language in ["en", "de"] {
            let mut config = AppConfig::default();
            config.locale.language = language.into();
            assert!(normalize_effective_locale(&mut config).is_none());
            assert_eq!(config.locale.language, language);
        }
    }

    #[test]
    fn startup_locale_and_theme_warnings_combine() {
        let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
        let theme = ThemeStartupWarning::InvalidThemeFileValue {
            value: "../theme.toml".into(),
        };
        surface_startup_config_warnings(
            &mut executor,
            Some("Unsupported language 'fr'; using English ('en')."),
            Some(&theme),
            &[],
        );
        let message = &executor.status_alert().unwrap().message;
        assert!(message.starts_with("Unsupported language 'fr'"));
        assert!(message.contains("Invalid theme.file"));
    }

    #[test]
    fn startup_invalid_link_scheme_keys_surface_warning() {
        let mut config = AppConfig::default();
        config.links.schemes = [
            ("1note".to_string(), "x".to_string()),
            ("onenote".to_string(), "📓".to_string()),
        ]
        .into();
        let ignored_keys = config.resolve_link_schemes();
        let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);

        surface_startup_config_warnings(&mut executor, None, None, &ignored_keys);

        let alert = executor.status_alert().expect("warning should be set");
        assert_eq!(
            alert.level,
            crate::core::commands::StatusAlertLevel::Warning
        );
        assert!(alert.message.contains("[links.schemes]"));
        assert!(alert.message.contains("'1note'"));
        assert!(!alert.message.contains("onenote"));
        assert!(
            config
                .visual
                .link_schemes
                .is_recognised_by_scheme_rule("onenote")
        );
    }

    #[test]
    fn startup_conflict_error_overrides_warnings() {
        let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
        surface_startup_config_warnings(&mut executor, Some("locale"), None, &[]);
        surface_conflict_startup_error(&mut executor, "Git conflict".into());
        let alert = executor.status_alert().unwrap();
        assert_eq!(alert.level, crate::core::commands::StatusAlertLevel::Error);
        assert_eq!(alert.message, "Git conflict");
    }

    #[test]
    fn startup_retained_stash_error_overrides_warnings() {
        let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
        surface_startup_config_warnings(&mut executor, Some("locale"), None, &[]);
        prepare_for_retained_stash_startup_error(&mut executor);
        executor.set_status_error("retained stash".into());
        let alert = executor.status_alert().unwrap();
        assert_eq!(alert.level, crate::core::commands::StatusAlertLevel::Error);
        assert_eq!(alert.message, "retained stash");
    }

    #[test]
    fn startup_conflict_error_survives_retained_stash() {
        let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
        surface_conflict_startup_error(&mut executor, "Git conflict".into());
        prepare_for_retained_stash_startup_error(&mut executor);
        if executor.status_alert().is_none() {
            executor.set_status_error("retained stash".into());
        }
        assert_eq!(executor.status_alert().unwrap().message, "Git conflict");
    }

    #[test]
    fn startup_prompts_for_workspace_when_last_opened_is_missing() {
        let state = WorkspaceState::default();
        assert!(should_prompt_for_workspace_on_startup(&state));
    }

    #[test]
    fn startup_uses_workspace_when_last_opened_exists() {
        let state = WorkspaceState {
            last_opened: Some(PathBuf::from("/tmp/workspace")),
            ..WorkspaceState::default()
        };
        assert!(!should_prompt_for_workspace_on_startup(&state));
    }

    fn loaded_current_journal_executor(
        workspace_dir: &Path,
        config: &AppConfig,
    ) -> (CommandExecutor, PageKey) {
        let journal_name = format_journal_filename(chrono::Local::now().date_naive());
        let page_key = PageKey::from_name(&journal_name);
        let journal_path = workspace_dir
            .join("journals")
            .join(format!("{journal_name}.md"));
        std::fs::create_dir_all(journal_path.parent().expect("journal directory")).unwrap();
        std::fs::write(&journal_path, "- loaded current journal\n").unwrap();

        let document = load_document(workspace_dir, config).expect("journal should load");
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let executor = create_executor_from_document(document, link_index, 1000);
        (executor, page_key)
    }

    #[test]
    fn initialize_startup_mode_preserves_clean_loaded_current_journal() {
        let workspace = tempfile::tempdir().unwrap();
        let config = AppConfig::default();
        let (mut executor, page_key) = loaded_current_journal_executor(workspace.path(), &config);

        assert!(!executor.document.get_page(&page_key).unwrap().dirty);
        initialize_startup_mode(&mut executor, workspace.path(), &config);

        let page = executor.document.get_page(&page_key).unwrap();
        assert!(!page.dirty);
        assert_eq!(
            executor
                .document
                .get_block(&page.root_blocks[0])
                .unwrap()
                .text_content(),
            "loaded current journal"
        );
    }

    #[test]
    fn initialize_startup_mode_persists_new_current_journal_to_canonical_path_and_marks_clean() {
        let workspace = tempfile::tempdir().unwrap();
        let config = AppConfig::default();
        let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
        let journal_name = format_journal_filename(chrono::Local::now().date_naive());
        let page_key = PageKey::from_name(&journal_name);
        let expected_path = workspace
            .path()
            .join("journals")
            .join(format!("{journal_name}.md"));

        initialize_startup_mode(&mut executor, workspace.path(), &config);

        assert!(expected_path.is_file());
        assert!(!executor.document.get_page(&page_key).unwrap().dirty);
    }

    #[test]
    fn initialize_startup_mode_keeps_new_current_journal_dirty_when_save_fails() {
        let workspace = tempfile::tempdir().unwrap();
        let config = AppConfig::default();
        let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1000);
        let journal_name = format_journal_filename(chrono::Local::now().date_naive());
        let page_key = PageKey::from_name(&journal_name);
        std::fs::write(workspace.path().join("journals"), "not a directory").unwrap();

        initialize_startup_mode(&mut executor, workspace.path(), &config);

        assert!(executor.document.get_page(&page_key).unwrap().dirty);
    }

    #[test]
    fn initialize_startup_mode_preserves_recovery_dirty_current_journal() {
        let workspace = tempfile::tempdir().unwrap();
        let config = AppConfig::default();
        let journal_name = format_journal_filename(chrono::Local::now().date_naive());
        let page_key = PageKey::from_name(&journal_name);
        let mut recovery_document = Document::new();
        recovery_document.get_or_create_page(journal_name);
        let block_id = recovery_document.create_block_with_text("recovered current journal");
        assert!(recovery_document.add_root_block_to_page(&page_key, block_id));
        recovery_document.mark_page_dirty(&page_key);
        assert_eq!(
            write_recovery_artifact(&recovery_document, workspace.path()).unwrap(),
            1
        );

        let mut recovered_document = Document::new();
        assert_eq!(
            recover_dirty_pages(&mut recovered_document, workspace.path()).unwrap(),
            vec![page_key.clone()]
        );
        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = create_executor_from_document(recovered_document, link_index, 1000);

        initialize_startup_mode(&mut executor, workspace.path(), &config);

        assert!(executor.document.get_page(&page_key).unwrap().dirty);
    }

    /// Which page comes first is random, so most of them are empty.
    #[test]
    fn empty_page_files_do_not_discard_the_loaded_pages() {
        let workspace = tempfile::tempdir().unwrap();
        let config = AppConfig::default();
        let pages = workspace.path().join("pages");
        std::fs::create_dir_all(&pages).unwrap();
        for number in 0..20 {
            std::fs::write(pages.join(format!("Empty {number}.md")), "").unwrap();
        }
        let mut document = load_document(workspace.path(), &config).unwrap();
        let page_key = document
            .get_or_create_page("Unsaved".to_string())
            .key
            .clone();
        let block_id = document.create_block_with_text("only here");
        assert!(document.add_root_block_to_page(&page_key, block_id));
        document.mark_page_dirty(&page_key);

        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = create_executor_from_document(document, link_index, 1000);
        initialize_startup_mode(&mut executor, workspace.path(), &config);

        let block = executor.document.get_block(&block_id).unwrap();
        assert_eq!(block.text_content(), "only here");
        assert!(executor.document.get_page(&page_key).unwrap().dirty);
    }

    #[test]
    fn an_empty_journal_of_today_is_opened_without_a_conflict() {
        let workspace = tempfile::tempdir().unwrap();
        let config = AppConfig::default();
        let journal_name = format_journal_filename(chrono::Local::now().date_naive());
        for (folder, name, content) in [
            ("journals", journal_name.as_str(), ""),
            ("pages", "Other", "- text\n"),
        ] {
            let folder = workspace.path().join(folder);
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join(format!("{name}.md")), content).unwrap();
        }
        let document = load_document(workspace.path(), &config).unwrap();

        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = create_executor_from_document(document, link_index, 1000);
        initialize_startup_mode(&mut executor, workspace.path(), &config);

        assert_eq!(executor.document.pages().count(), 2);
        assert_eq!(executor.document.dirty_page_count(), 0);
        let journals = std::fs::read_dir(workspace.path().join("journals")).unwrap();
        assert_eq!(journals.count(), 1);
    }

    #[test]
    fn a_workspace_of_empty_page_files_keeps_its_pages() {
        let workspace = tempfile::tempdir().unwrap();
        let config = AppConfig::default();
        let pages = workspace.path().join("pages");
        std::fs::create_dir_all(&pages).unwrap();
        std::fs::write(pages.join("Empty.md"), "").unwrap();
        let document = load_document(workspace.path(), &config).unwrap();

        let link_index = Rc::new(RefCell::new(LinkIndex::new()));
        let mut executor = create_executor_from_document(document, link_index, 1000);
        initialize_startup_mode(&mut executor, workspace.path(), &config);

        let page = executor.document.get_page(&PageKey::from_name("Empty"));
        assert!(!page.unwrap().dirty);
        assert_eq!(std::fs::read(pages.join("Empty.md")).unwrap(), b"");
    }

    fn startup_with_last_opened(workspace: &Path) -> (tempfile::TempDir, PathBuf, Vec<u8>) {
        let state_dir = tempfile::tempdir().unwrap();
        let state_path = state_dir.path().join("workspaces.toml");
        let state = WorkspaceState {
            last_opened: Some(workspace.to_path_buf()),
            ..WorkspaceState::default()
        };
        state.save_to_path(&state_path).unwrap();
        let bytes = std::fs::read(&state_path).unwrap();
        (state_dir, state_path, bytes)
    }

    fn write_marker(workspace: &Path, text: &str) {
        std::fs::create_dir_all(workspace.join(".sinota")).unwrap();
        std::fs::write(marker_path(workspace), text).unwrap();
    }

    #[test]
    fn startup_refuses_newer_and_unreadable_markers_without_writing() {
        for text in [
            "format_version = 2\n",
            "format_version = 0\n",
            "format_version = -1\n",
            "format_version = \"1\"\n",
            "other = 1\n",
            "format_version = [",
        ] {
            let workspace = tempfile::tempdir().unwrap();
            write_marker(workspace.path(), text);
            std::fs::create_dir_all(workspace.path().join(".sinota/log")).unwrap();
            std::fs::write(workspace.path().join(".sinota/log/sinota.log"), "old").unwrap();
            let (_state_dir, state_path, state_bytes) = startup_with_last_opened(workspace.path());
            let before = snapshot_tree(workspace.path());

            let startup = prepare_startup_workspace(&AppConfig::default(), state_path.clone());

            assert!(!startup.ready, "{text}");
            let refusal = startup.refusal.expect("refusal");
            assert_eq!(refusal.workspace(), workspace.path());
            assert_eq!(snapshot_tree(workspace.path()), before, "{text}");
            assert_eq!(std::fs::read(&state_path).unwrap(), state_bytes, "{text}");
            assert_eq!(startup.state.last_opened.as_deref(), Some(workspace.path()));
        }
    }

    #[test]
    fn startup_opens_missing_and_current_markers() {
        for text in [None, Some("format_version = 1\n")] {
            let workspace = tempfile::tempdir().unwrap();
            std::fs::write(workspace.path().join("a.md"), "- a\n").unwrap();
            if let Some(text) = text {
                write_marker(workspace.path(), text);
            }
            let (_state_dir, state_path, _) = startup_with_last_opened(workspace.path());

            let startup = prepare_startup_workspace(&AppConfig::default(), state_path);

            assert!(startup.ready);
            assert!(startup.refusal.is_none());
            // The marker is added later, after the startup Git batch.
            assert_eq!(
                marker_path(workspace.path()).exists(),
                text.is_some(),
                "{text:?}"
            );
        }
    }

    #[test]
    fn startup_asks_for_a_workspace_without_page_files_and_creates_nothing() {
        let parent = tempfile::tempdir().unwrap();
        let left_behind = parent.path().join("left-behind");
        for folder in ["pages", "journals", ".sinota"] {
            std::fs::create_dir_all(left_behind.join(folder)).unwrap();
        }
        for workspace in [parent.path().join("missing"), left_behind] {
            let (_state_dir, state_path, state_bytes) = startup_with_last_opened(&workspace);
            let before = snapshot_tree(parent.path());

            let startup = prepare_startup_workspace(&AppConfig::default(), state_path.clone());

            assert!(!startup.ready);
            assert!(startup.refusal.is_none());
            assert_eq!(startup.missing.as_deref(), Some(workspace.as_path()));
            assert_eq!(startup.state.last_opened.as_deref(), Some(&*workspace));
            assert_eq!(snapshot_tree(parent.path()), before);
            assert_eq!(std::fs::read(&state_path).unwrap(), state_bytes);
        }
    }

    #[cfg(unix)]
    #[test]
    fn startup_opens_a_workspace_whose_pages_lie_in_unreadable_journal_folders() {
        let workspace = tempfile::tempdir().unwrap();
        let year = workspace.path().join("journals/2025");
        std::fs::create_dir_all(&year).unwrap();
        std::fs::write(year.join("2025_01_01.md"), "- a\n").unwrap();
        let (_state_dir, state_path, _) = startup_with_last_opened(workspace.path());
        let Some(_locked) = crate::core::permission_test_support::Unreadable::new(year) else {
            return;
        };

        let startup = prepare_startup_workspace(&AppConfig::default(), state_path);

        assert!(startup.ready);
        assert_eq!(startup.missing, None);
    }

    #[cfg(unix)]
    #[test]
    fn startup_asks_for_a_workspace_which_can_be_entered_but_not_listed() {
        let parent = tempfile::tempdir().unwrap();
        let left_behind = parent.path().join("left-behind");
        std::fs::create_dir(&left_behind).unwrap();
        let (_state_dir, state_path, state_bytes) = startup_with_last_opened(&left_behind);
        let Some(_locked) =
            crate::core::permission_test_support::Unreadable::not_listable(left_behind.clone())
        else {
            return;
        };

        let startup = prepare_startup_workspace(&AppConfig::default(), state_path.clone());

        assert!(!startup.ready);
        assert_eq!(startup.missing.as_deref(), Some(left_behind.as_path()));
        assert_eq!(startup.state.last_opened.as_deref(), Some(&*left_behind));
        assert_eq!(std::fs::read(&state_path).unwrap(), state_bytes);
    }

    #[cfg(unix)]
    fn read_only(path: &Path) -> bool {
        use std::os::unix::fs::PermissionsExt;
        let mut permissions = std::fs::metadata(path).unwrap().permissions();
        permissions.set_mode(0o555);
        std::fs::set_permissions(path, permissions).unwrap();
        // Permissions are not enforced for root.
        let probe = path.join(".probe");
        let writable = std::fs::create_dir(&probe).is_ok();
        let _ = std::fs::remove_dir(&probe);
        !writable
    }

    #[cfg(unix)]
    fn restore_writable(path: &Path) {
        use std::os::unix::fs::PermissionsExt;
        let mut permissions = std::fs::metadata(path).unwrap().permissions();
        permissions.set_mode(0o755);
        std::fs::set_permissions(path, permissions).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn startup_fallback_with_newer_marker_is_refused_without_writing() {
        let parent = tempfile::tempdir().unwrap();
        let blocked = parent.path().join("blocked");
        std::fs::create_dir(&blocked).unwrap();
        // It holds a page file, but its folders cannot be created.
        std::fs::write(blocked.join("a.md"), "- a\n").unwrap();
        let fallback = tempfile::tempdir().unwrap();
        write_marker(fallback.path(), "format_version = 2\n");
        let (_state_dir, state_path, state_bytes) = startup_with_last_opened(&blocked);
        let before = snapshot_tree(fallback.path());
        if !read_only(&blocked) {
            return;
        }

        let startup = super::prepare_startup_workspace_with_fallback(
            &AppConfig::default(),
            state_path.clone(),
            fallback.path().to_path_buf(),
        );
        restore_writable(&blocked);

        assert!(!startup.ready);
        assert_eq!(startup.refusal.unwrap().workspace(), fallback.path());
        assert_eq!(snapshot_tree(fallback.path()), before);
        assert_eq!(std::fs::read(&state_path).unwrap(), state_bytes);
    }

    #[test]
    fn abandoning_refused_workspace_stops_logging_into_it() {
        let workspace = tempfile::tempdir().unwrap();
        let log_path = workspace.path().join(".sinota/log/sinota.log");
        std::fs::create_dir_all(log_path.parent().unwrap()).unwrap();
        let target = crate::core::logging::LogTarget::new();
        target.set_path(log_path.clone());
        target.append("before");

        super::abandon_refused_workspace(|| target.clear());
        target.append("after");

        let content = std::fs::read_to_string(&log_path).unwrap();
        assert!(content.contains("before"));
        assert!(!content.contains("after"));
        assert!(target.path().is_none());
    }

    #[cfg(unix)]
    #[test]
    fn open_succeeds_when_marker_cannot_be_written() {
        let workspace = tempfile::tempdir().unwrap();
        let mut config = AppConfig::default();
        config.git.enabled = false;
        std::fs::create_dir_all(workspace.path().join("pages")).unwrap();
        std::fs::write(workspace.path().join("pages/a.md"), "- a\n").unwrap();
        let sinota_dir = workspace.path().join(".sinota");
        std::fs::create_dir_all(&sinota_dir).unwrap();
        if !read_only(&sinota_dir) {
            return;
        }

        let result = crate::app::workspace_open::prepare_workspace_open(workspace.path(), &config);
        restore_writable(&sinota_dir);

        assert!(result.is_ok());
        assert!(!marker_path(workspace.path()).exists());
    }

    #[test]
    fn startup_open_adds_missing_marker_after_git_without_touching_pages() {
        let workspace = tempfile::tempdir().unwrap();
        let config = AppConfig::default();
        std::fs::create_dir_all(workspace.path().join("pages")).unwrap();
        let page = workspace.path().join("pages/a.md");
        std::fs::write(&page, "- a\n").unwrap();

        crate::app::workspace_open::prepare_workspace_open(workspace.path(), &config).unwrap();

        assert_eq!(
            std::fs::read_to_string(marker_path(workspace.path())).unwrap(),
            "format_version = 1\n"
        );
        assert_eq!(std::fs::read(&page).unwrap(), b"- a\n");
    }

    #[test]
    fn startup_open_refuses_marker_that_arrives_after_check() {
        let workspace = tempfile::tempdir().unwrap();
        let mut config = AppConfig::default();
        config.git.enabled = true;
        config.git.auto_pull_on_load = false;
        let marker_dir = workspace.path().to_path_buf();

        // Simulates a marker pulled in by the startup Git batch.
        let result = crate::app::workspace_open::prepare_workspace_open_after_git_for_test(
            workspace.path(),
            &config,
            move |_, _| {
                write_marker(&marker_dir, "format_version = 2\n");
                crate::app::workspace_open::StartupGitState::default()
            },
        );

        assert!(matches!(
            result,
            Err(crate::app::workspace_open::WorkspaceOpenError::FormatRefused(_))
        ));
        assert_eq!(
            std::fs::read_to_string(marker_path(workspace.path())).unwrap(),
            "format_version = 2\n"
        );
    }
}
