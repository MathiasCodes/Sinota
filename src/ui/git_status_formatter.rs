//! Git status formatting for UI display with internationalization support.
//!
//! This module provides formatting functions for Git status information,
//! using the `rust_i18n::t!()` macro for all user-facing strings.
//!
//! ## Architecture
//! - **Core** (`src/core/git/status.rs`): Provides `GitStatus` enum (data only)
//! - **UI** (this module): Handles formatting with i18n support
//! - **Status Bar**: Calls formatter to display Git status
//!
//! ## Translation Keys
//! All strings use keys from `locales/en.yml`:
//! - `git.clean` - "Git: Clean"
//! - `git.dirty` - "Git: %{parts}"
//! - `git.conflict` - "Git: Conflict"
//! - `git.error` - "Git: Error"
//! - `git.uncommitted` - "*%{count}"
//! - `git.ahead` - "↑%{count}"
//! - `git.behind` - "↓%{count}"

use crate::core::git::GitStatus;

/// Format Git status for display in status bar
///
/// # Arguments
/// * `status` - Git status to format
/// * `locale` - Locale used to resolve display strings
///
/// # Returns
/// Formatted status string (e.g., "Git: Clean", "Git: *3 ↑2 ↓1")
///
/// # Examples
/// ```
/// use sinota::core::git::GitStatus;
/// use sinota::ui::git_status_formatter::format_git_status;
///
/// let status = GitStatus::Clean;
/// assert_eq!(format_git_status(&status, "en"), "Git: Clean");
///
/// let status = GitStatus::Dirty {
///     uncommitted: 3,
///     ahead: 2,
///     behind: 1,
/// };
/// assert_eq!(format_git_status(&status, "en"), "Git: *3 ↑2 ↓1");
/// ```
pub fn format_git_status(status: &GitStatus, locale: &str) -> String {
    match status {
        GitStatus::Clean => rust_i18n::t!("git.clean", locale = locale).to_string(),
        GitStatus::Dirty {
            uncommitted,
            ahead,
            behind,
        } => {
            let mut parts = Vec::new();
            if *uncommitted > 0 {
                parts.push(
                    rust_i18n::t!("git.uncommitted", locale = locale, count = uncommitted)
                        .to_string(),
                );
            }
            if *ahead > 0 {
                parts.push(rust_i18n::t!("git.ahead", locale = locale, count = ahead).to_string());
            }
            if *behind > 0 {
                parts
                    .push(rust_i18n::t!("git.behind", locale = locale, count = behind).to_string());
            }
            if parts.is_empty() {
                rust_i18n::t!("git.clean", locale = locale).to_string()
            } else {
                rust_i18n::t!("git.dirty", locale = locale, parts = parts.join(" ")).to_string()
            }
        }
        GitStatus::Conflict => rust_i18n::t!("git.conflict", locale = locale).to_string(),
        GitStatus::Error(_) => rust_i18n::t!("git.error", locale = locale).to_string(),
        GitStatus::Offline => rust_i18n::t!("git.error", locale = locale).to_string(),
    }
}

pub fn format_optional_git_status(status: Option<&GitStatus>, locale: &str) -> Option<String> {
    status.map(|status| format_git_status(status, locale))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_clean() {
        let status = GitStatus::Clean;
        assert_eq!(format_git_status(&status, "en"), "Git: Clean");
    }

    #[test]
    fn test_format_uncommitted_only() {
        let status = GitStatus::Dirty {
            uncommitted: 3,
            ahead: 0,
            behind: 0,
        };
        assert_eq!(format_git_status(&status, "en"), "Git: *3");
    }

    #[test]
    fn test_format_ahead_only() {
        let status = GitStatus::Dirty {
            uncommitted: 0,
            ahead: 2,
            behind: 0,
        };
        assert_eq!(format_git_status(&status, "en"), "Git: ↑2");
    }

    #[test]
    fn test_format_behind_only() {
        let status = GitStatus::Dirty {
            uncommitted: 0,
            ahead: 0,
            behind: 1,
        };
        assert_eq!(format_git_status(&status, "en"), "Git: ↓1");
    }

    #[test]
    fn test_format_all_dirty() {
        let status = GitStatus::Dirty {
            uncommitted: 3,
            ahead: 2,
            behind: 1,
        };
        assert_eq!(format_git_status(&status, "en"), "Git: *3 ↑2 ↓1");
    }

    #[test]
    fn test_format_conflict() {
        let status = GitStatus::Conflict;
        assert_eq!(format_git_status(&status, "en"), "Git: Conflict");
    }

    #[test]
    fn test_format_error() {
        let status = GitStatus::Error("test error".to_string());
        assert_eq!(format_git_status(&status, "en"), "Git: Error");
    }

    #[test]
    fn test_format_offline() {
        let status = GitStatus::Offline;
        assert_eq!(format_git_status(&status, "en"), "Git: Error");
    }

    #[test]
    fn test_format_no_participating_roots() {
        assert_eq!(format_optional_git_status(None, "en"), None);
        assert_eq!(
            format_optional_git_status(Some(&GitStatus::Clean), "de"),
            Some("Git: Sauber".to_owned())
        );
    }

    #[test]
    fn test_format_with_german_locale() {
        // Test all status types in German
        assert_eq!(format_git_status(&GitStatus::Clean, "de"), "Git: Sauber");
        assert_eq!(
            format_git_status(&GitStatus::Conflict, "de"),
            "Git: Konflikt"
        );
        assert_eq!(
            format_git_status(&GitStatus::Error("test".to_string()), "de"),
            "Git: Fehler"
        );

        let dirty = GitStatus::Dirty {
            uncommitted: 3,
            ahead: 2,
            behind: 1,
        };
        assert_eq!(format_git_status(&dirty, "de"), "Git: *3 ↑2 ↓1");
    }

    #[test]
    fn test_format_with_english_locale() {
        // Test all status types in English
        assert_eq!(format_git_status(&GitStatus::Clean, "en"), "Git: Clean");
        assert_eq!(
            format_git_status(&GitStatus::Conflict, "en"),
            "Git: Conflict"
        );
        assert_eq!(
            format_git_status(&GitStatus::Error("test".to_string()), "en"),
            "Git: Error"
        );

        let dirty = GitStatus::Dirty {
            uncommitted: 3,
            ahead: 2,
            behind: 1,
        };
        assert_eq!(format_git_status(&dirty, "en"), "Git: *3 ↑2 ↓1");
    }

    #[test]
    fn test_symbols_invariant_across_locales() {
        // Test that symbols remain the same in both locales
        let dirty = GitStatus::Dirty {
            uncommitted: 1,
            ahead: 1,
            behind: 1,
        };

        let en_result = format_git_status(&dirty, "en");

        let de_result = format_git_status(&dirty, "de");

        // Both should contain the same symbols
        assert!(en_result.contains('*'));
        assert!(en_result.contains('↑'));
        assert!(en_result.contains('↓'));
        assert!(de_result.contains('*'));
        assert!(de_result.contains('↑'));
        assert!(de_result.contains('↓'));
    }
}
