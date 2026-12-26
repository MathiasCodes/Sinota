// Sinota - Personal Knowledge Base TUI
// Main entry point
//
// Implements the application lifecycle as specified in spec/90-application-lifecycle.md
//
// Many modules are defined ahead of full integration; silence dead_code warnings
// until later phases wire everything into the runtime.
#![allow(dead_code)]

// Internationalization (i18n) - Load translations at compile time
// This makes the t!() macro available throughout the binary
use rust_i18n::i18n;
i18n!("locales", fallback = "en");

// Module declarations
mod app;
mod core;
mod render;
mod ui;

#[cfg(all(test, feature = "tui-runtime-tests"))]
#[path = "ui/tui/tests/runtime_workflow.rs"]
mod tui_runtime_workflow;

use std::io::IsTerminal;
use std::panic;

use crate::app::entry_helpers::{
    CliParseResult, check_stdout_for_mode, parse_cli_args, restore_terminal,
};
use crate::app::key_debug::run_key_debug;
use crate::app::runtime::runner::run_app;
use crate::core::logging::log_panic;

fn main() {
    // Earliest instant for the startup timing record (spec 90 §2.1.5).
    let process_start = std::time::Instant::now();
    let cli_request = match parse_cli_args() {
        CliParseResult::Run(request) => request,
        CliParseResult::Exit(code) => std::process::exit(code),
    };

    // Interactive mode needs a terminal on stdout (spec 90 §2.1.1). Exit before
    // any config, workspace, log or terminal access, and skip restore_terminal().
    if let Err(message) = check_stdout_for_mode(cli_request.mode, std::io::stdout().is_terminal()) {
        eprintln!("{message}");
        std::process::exit(1);
    }

    // === Panic Recovery (spec 4.2) ===
    let original_hook = panic::take_hook();
    panic::set_hook(Box::new(move |panic_info| {
        log_panic(panic_info);
        // Restore terminal before printing panic info
        restore_terminal();
        original_hook(panic_info);
    }));

    // Run the application
    let result = match cli_request.mode {
        crate::app::entry_helpers::CliMode::Run => run_app(cli_request, process_start),
        crate::app::entry_helpers::CliMode::KeyDebug => run_key_debug().map(|()| None),
    };

    // === Shutdown Sequence (spec 4.1) ===
    restore_terminal();

    match result {
        // Text which could not be stored in the workspace (spec 4.5)
        Ok(Some(message)) => eprintln!("{message}"),
        Ok(None) => {}
        Err(err) => {
            eprintln!("Error: {}", err);
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod fallback_tests {
    use rust_i18n::i18n;

    i18n!("tests/fixtures/i18n-fallback", fallback = "en");

    #[test]
    fn fallback_english_only_for_german_gap() {
        assert_eq!(super::_RUST_I18N_FALLBACK_LOCALE, Some(&["en"][..]));
        assert_eq!(
            _rust_i18n_try_translate("de", "fixture.only_english").as_deref(),
            Some("English-only fixture")
        );
        assert_eq!(
            _rust_i18n_try_translate("en", "fixture.only_english").as_deref(),
            Some("English-only fixture")
        );
    }

    #[test]
    fn fallback_present_german_unchanged() {
        assert_eq!(
            _rust_i18n_try_translate("de", "fixture.present").as_deref(),
            Some("Auf Deutsch vorhanden")
        );
        assert_eq!(
            rust_i18n::t!("dialogs.quick_open.hint_open", locale = "de"),
            "Öffnen"
        );
    }

    #[test]
    fn fallback_missing_both_returns_key() {
        assert_eq!(_rust_i18n_try_translate("de", "fixture.unknown"), None);
        assert_eq!(
            rust_i18n::t!("fixture.unknown", locale = "de"),
            "fixture.unknown"
        );
    }
}
