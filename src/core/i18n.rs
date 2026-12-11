//! Internationalization (i18n) module
//!
//! Provides multi-language support for user-visible UI strings using the `rust-i18n` crate.
//!
//! # Supported Languages
//! - English (`en`) — Default fallback language
//! - German (`de`) — Full translation available
//!
//! # Usage
//! ```ignore
//! // Simple string
//! let label = rust_i18n::t!("status_bar.link_prefix");  // "Link: " (en) / "Link: " (de)
//!
//! // With variables
//! let msg = rust_i18n::t!("git.uncommitted", count = 3);  // "*3"
//! ```
//!
//! # Configuration
//! Language is configured in `config.toml`:
//! ```toml
//! [locale]
//! language = "en"  # or "de"
//! ```

/// Initialize i18n system with configured language
///
/// Sets the active locale for the application. This should be called once
/// during application startup, after configuration is loaded.
///
/// # Arguments
/// * `language` - ISO 639-1 language code (e.g., "en", "de")
///
/// # Fallback Behavior
/// - If the language is not available, falls back to English
/// - If a translation key is missing, shows English fallback
/// - Debug builds log warnings for missing keys
///
/// # Example
/// ```ignore
/// use sinota::core::i18n;
///
/// // Initialize with English
/// i18n::init_i18n("en");
///
/// // Initialize with German
/// i18n::init_i18n("de");
/// ```
pub fn effective_locale(language: &str) -> (&'static str, Option<String>) {
    match language {
        "en" => ("en", None),
        "de" => ("de", None),
        rejected => (
            "en",
            Some(format!(
                "Unsupported language '{rejected}'; using English ('en')."
            )),
        ),
    }
}

pub fn init_i18n(language: &str) {
    rust_i18n::set_locale(language);
}

/// Get current active locale
///
/// Returns the ISO 639-1 language code of the currently active locale.
/// Useful for debugging and logging.
///
/// # Returns
/// String with language code (e.g., "en", "de")
///
/// # Example
/// ```ignore
/// use sinota::core::i18n;
///
/// i18n::init_i18n("de");
/// assert_eq!(i18n::current_locale(), "de");
/// ```
pub fn current_locale() -> String {
    rust_i18n::locale().to_string()
}

#[cfg(test)]
mod tests {
    use super::effective_locale;

    #[test]
    fn effective_locale_accepts_supported_languages() {
        assert_eq!(effective_locale("en"), ("en", None));
        assert_eq!(effective_locale("de"), ("de", None));
    }

    #[test]
    fn effective_locale_rejects_unsupported_languages() {
        for rejected in ["", "EN", "dE", "de-DE", "fr"] {
            let (effective, warning) = effective_locale(rejected);
            assert_eq!(effective, "en");
            let warning = warning.expect("unsupported language should warn");
            assert!(warning.contains(rejected));
            assert!(warning.contains("en"));
        }
    }
}
