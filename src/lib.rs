// Sinota - Personal Knowledge Base TUI
// Library module
//
// Many modules are defined ahead of integration with the TUI; silence
// dead_code warnings until later phases wire everything into the runtime.
#![allow(dead_code)]

// Internationalization (i18n) - Load translations at compile time
// This makes the t!() macro available throughout the crate
use rust_i18n::i18n;
i18n!("locales", fallback = "en");

// Module declarations
pub mod core;
pub mod render;
pub mod ui;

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
