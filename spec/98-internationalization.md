# Internationalization (i18n)

## Depends on
  - 15-configuration.md (Configuration loading)
  - 90-application-lifecycle.md (Startup sequence)
## Related
  - 40-rendering-pipeline.md (UI rendering)
  - 85-git-integration.md (Git status display)

---

## 1. Goals & Non-Goals

### Goals
- Support multiple languages for user-visible UI strings
- Provide English and German translations
- Automatic fallback to English for missing translations
- Language selection via configuration file
- Maintain clean separation between Core (language-independent) and UI (translatable)
- Keep locale resolution provable without process-global mutation at runtime

### Non-Goals
- Runtime language switching via hotkey
- Locale-specific date formatting (use existing `journal_title_template` config)
- Translation of keyboard shortcuts (keys remain invariant, e.g., "^O", "Esc")
- Translation of technical identifiers (code block languages, Git symbols)
- Translation of Core error messages (remain English for consistency)
- Community translation workflow (self-maintained for now)
- Pluralization rules (not needed for current UI strings)

---

## 2. Architecture Principles

### 2.1 Core vs. UI Separation
**Principle:** Internationalization is **exclusively a UI concern**.

- **Core (`src/core/`):** Remains language-independent
  - Error messages stay in English (standard in Rust ecosystem)
  - Business logic has no knowledge of i18n
  - Testable without language dependencies

- **UI (`src/ui/`):** All user-visible strings are translatable
  - Status bar labels, hints, messages
  - Dialog titles and error displays
  - Git status formatting (moved from Core to UI)

### 2.2 Translation Scope
**Translatable:**
- UI labels and descriptions (e.g., "Open", "Search", "Quit")
- User-facing messages (e.g., "Path is required")
- Git status text (e.g., "Git: Clean", "Git: Conflict")
- Command descriptions (short for status bar, long for ? dialog)
- Modifier key labels (e.g., "Ctrl", "Alt", "Shift")
- Workspace-switcher help text, empty-state text, and confirmation prompts
- Default callout labels (`spec/60-content-formatting.md` §3.4B.5), unless
  `visual.callouts.<kind>.label` is configured

**Not Translatable (Invariant):**
- Callout keywords in stored text (`NOTE`, `TIP`, `IMPORTANT`, `WARNING`,
  `CAUTION`)
- Keyboard shortcut keys (e.g., "O", "Esc", "P" - the actual keys)
- Modifier key symbols in shortcuts (e.g., "^" for Ctrl remains "^")
- Technical symbols (e.g., "*", "↑", "↓", " · ")
- Code block language names (e.g., "rust", "python")
- Core error messages (remain English)

### 2.3 Locale Resolution And Ownership
**Principle:** The active locale is installed exactly once and is never mutated
afterwards.

- The process-global locale is installed during startup from `locale.language`
  (see §5.1). No other production code and no test mutates it.
- `t!` without an explicit locale argument resolves through that
  startup-installed locale.
- The following leaf formatters take the locale as an explicit parameter so that
  their locale dependence is provable without mutating global state:
  - `src/ui/git_status_formatter.rs` — Git status formatting
  - `src/ui/which_key.rs` — registry and namespace label helpers

  Their callers pass `locale.language` from the effective `AppConfig`.
- Tests assert locale-dependent output either through an explicit locale
  argument (`t!(key, locale = "de")`) or through the locale-explicit formatters
  above. Tests never install a locale.

**Consequence:** The full test suite is valid under parallel execution, because
no test changes what a concurrently running test observes.

---

## 3. Implementation Strategy

### 3.1 i18n Library: `rust-i18n`
**Rationale:**
- Simple macro-based API: `t!("status_bar.open")`
- Compile-time embedding of translations (zero runtime overhead)
- YAML format for translation files (human-readable, Git-friendly)
- Automatic fallback to English for missing keys
- No C dependencies (pure Rust, cross-platform)

**Usage Example:**
```rust
use rust_i18n::t;

// Simple string
let label = t!("status_bar.open");  // "Open" (en) / "Öffnen" (de)

// With variables
let msg = t!("git.dirty", uncommitted = 3, ahead = 2);
// "Git: *3 ↑2" (en/de - symbols remain invariant)
```

### 3.2 Translation File Structure
```
sinota/
├── locales/
│   ├── en.yml          # English (fallback)
│   ├── de.yml          # German
│   └── README.md       # Translation guidelines
├── src/
│   └── core/
│       └── i18n.rs     # i18n initialization
└── Cargo.toml
```

**Translation File Format (`locales/en.yml`):**
```yaml
status_bar:
  open: "Open"
  search: "Search"
  journal: "Journal"
  # ... more shortcut labels

commands:
  short:
    move_up: "Move Up"
    undo: "Undo"
    # ... more short descriptions (for status bar)
  long:
    move_up: "Move cursor up one line"
    undo: "Undo last change"
    # ... more long descriptions (for ? dialog)

modifiers:
  ctrl: "Ctrl"
  alt: "Alt"
  shift: "Shift"

git:
  clean: "Git: Clean"
  dirty: "Git: *%{uncommitted} ↑%{ahead} ↓%{behind}"
  # ... more status texts

dialogs:
  workspace_switcher:
    no_recent: "No recent workspaces"
    help_recent: "Select a workspace."
    help_recent_startup: "Select a workspace from the recent list."
    help_path: "Enter the path to an existing workspace, or to an empty or new directory that should be used as a workspace."
    help_path_startup: "Enter the path to an existing workspace, or to an empty or new directory that should be used as a workspace."
    confirm_non_empty_title: "Use directory as workspace?"
    confirm_non_empty_message: "The selected directory is not empty and does not appear to be a Sinota workspace."
    confirm_accept_hint: "Use anyway"
    confirm_cancel_hint: "Back"

errors:
  path_required: "Path is required"
  # ... more error messages
```

The workspace-switcher help texts above are explanatory-only examples. Shortcut
and action hints such as `Delete` removal or `Esc` quit/cancel behavior belong
in the global status bar, not in the dialog help copy.

---

## 4. Configuration Integration

### 4.1 Config File Extension
**File:** `config.toml`

**New Section:**
```toml
[locale]
# Language code (ISO 639-1): "en", "de"
# Falls back to "en" if translation missing or language unavailable
language = "en"
```

### 4.2 AppConfig Structure
**File:** `src/core/config.rs`

```rust
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct LocaleConfig {
    /// Language code (ISO 639-1): "en", "de", etc.
    pub language: String,
}

impl Default for LocaleConfig {
    fn default() -> Self {
        Self {
            language: "en".to_string(),
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct AppConfig {
    // ... existing fields
    #[serde(default)]
    pub locale: LocaleConfig,
}
```

### 4.3 Validation
- `en` and `de` are the supported exact configuration values. Any other value,
  including empty, differently cased, or malformed codes, produces one
  non-fatal startup warning and selects English (`en`). Do not silently retain
  the unsupported value in the effective `AppConfig`.
- A missing `[locale]` section uses the English default without a warning.
- Resolve the effective language once at startup before installing the locale
  and before passing `AppConfig` to locale-explicit UI formatters. Preserve the
  configured file; validation changes only the in-memory effective config.
- Do not reinstall the locale or revalidate `locale.language` on file-watcher
  notifications; changing languages still requires a restart (§2.3, §10.1).

---

## 5. Startup Integration

### 5.1 Initialization Sequence
**Locale-related order within the startup sequence (see
90-application-lifecycle.md §2.1):**

1. Load configuration and apply CLI overrides.
2. Resolve the effective `locale.language` against the supported catalogue
   languages, before any consumer receives the configuration.
3. Initialize logging once the workspace is resolved, or the startup logging
   level when no workspace is available; log the unsupported-locale warning.
4. Install the effective language with `init_i18n` before translated UI content
   is constructed. Other startup components retain their established order.

Step 4 is the only place in the repository that installs a locale. `init_i18n`
has exactly one caller; `rust_i18n::set_locale` is called only from
`init_i18n` (§2.3). Validation must precede that call and update the same
effective config consumed by both ambient translations and explicit-locale
leaf formatters. The warning identifies the rejected value and the English
replacement, emits one Warn-level event subject to the configured log-level
filter when a workspace log path is available (for example, `error` filters
it), and is surfaced through the existing Alert Box UX, including first-run
startup without a workspace log path. Never print the warning while the TUI
is in raw mode. When the locale warning coincides with theme and/or keymap
startup warnings, combine their message texts in one Warning-level Alert Box
in deterministic locale, theme, keymap order. Retain the keymap's existing
summary of any additional keymap warnings; do not silently discard the primary
keymap warning. The same startup-only composition also combines theme and
keymap warnings when no locale warning exists; each warning alone retains its
existing content. A startup Error-level alert (including Git conflict or retained
auto-stash recovery) replaces the combined warning; keymap warning creation
must not replace an Error-level alert. Do not change alert behavior outside
startup or the existing four-line Alert Box wrapping/clipping rule in
`spec/40-rendering-pipeline.md` §2.2. Warning texts are all present in the
Alert Box message even when a narrow viewport clips the visible lines.

### 5.2 i18n Module
**Files:** `src/lib.rs` and `src/main.rs` register the catalogues; the sole
startup locale setter remains in `src/core/i18n.rs`.

```rust
// Both crate roots register the same English fallback.
use rust_i18n::i18n;
i18n!("locales", fallback = "en");
```

```rust
// src/core/i18n.rs; called only after resolving the effective language.
/// Initialize i18n system with configured language
pub fn init_i18n(language: &str) {
    rust_i18n::set_locale(language);
}

/// Get current locale (for debugging/logging)
pub fn current_locale() -> String {
    rust_i18n::locale().to_string()
}
```

---

## 6. Fallback Strategy

### 6.1 Multi-Level Fallback
1. **Primary:** Configured language (`config.toml` → `locale.language`)
2. **Secondary:** English (hardcoded in `locales/en.yml`)
3. **Tertiary:** Key name (only if English translation missing - should never happen)

Both crate-root `i18n!` registrations must use `fallback = "en"`. If a key
exists only in English, translation must return its English text even when the
effective or explicitly requested locale is `de`. If the English catalogue
also lacks the key, expose the key name as the final diagnostic fallback; do
not present a misleading translated string.

### 6.2 Catalogue Completeness
- `locales/en.yml` is the reference set of flattened translation leaf keys.
  `locales/de.yml` must contain exactly the same keys: fail validation for a
  missing German key or a German-only key. Compare key paths, not translated
  values or YAML ordering; report the language, path, and missing/extra keys.
- Enforce this at test time as a required `cargo test` gate so that local and CI
  test runs catch catalogue drift before delivery. A standalone `cargo build`
  does not perform this test. Use the checked-in production catalogues, not a
  copied expectation list or the isolated fallback test fixtures.
- For each additional supported language, extend the English-reference key-set
  test to include that language and keep it in the required `cargo test` gate;
  do not add runtime catalogue scans.
- No per-translation missing-key logging, runtime catalogue check, or locale
  mutation is required. A key absent from both catalogues still displays its
  input key (§6.1); static key-set parity does not prove that all dynamically
  constructed or source-referenced keys exist in English.

---

## 7. Affected Modules

### 7.1 UI Modules (Require Changes)

| Module | Changes | Complexity |
|--------|---------|------------|
| `src/ui/status_bar.rs` | Replace shortcut labels with `t!()` calls | Medium |
| `src/ui/tui.rs` | Replace command descriptions with `t!()` calls (60+ strings) | Large |
| `src/ui/tui.rs` | Add modifier key localization helper | Small |
| `src/ui/workspace_switcher.rs` | Translate error message "Path is required" | Small |
| `src/ui/git_status_formatter.rs` | **New module:** Format Git status with i18n | Medium |
| `src/main.rs` | Add i18n initialization in startup sequence | Small |
| `src/ui/autocomplete.rs` | Translate inline autocomplete placeholder/action rows such as `New tag` | Small |

### 7.2 Core Modules (No Changes)
- `src/core/error.rs` — Error messages remain English
- `src/core/persistence.rs` — Error messages remain English
- `src/core/git/status.rs` — Only data structures, no formatting

### 7.3 Git Status Refactoring
**Current:** `GitStatus::format_for_statusbar()` in `src/core/git/status.rs`

**New Architecture:**
- `GitStatus` enum remains in Core (data only)
- New module `src/ui/git_status_formatter.rs` handles formatting with i18n
- Status bar calls formatter instead of `format_for_statusbar()`

**Rationale:**
- Clean separation: Core provides data, UI handles presentation
- Enables locale-specific formatting (if needed in future)
- Consistent with i18n architecture principles

---

## 8. Migration Strategy

### 8.1 String Replacement Patterns

**Before:**
```rust
shortcuts.push(("Open", "^O"));
```

**After:**
```rust
use rust_i18n::t;
shortcuts.push((t!("status_bar.open"), "^O"));
```

**Before (with variables):**
```rust
format!("Git: *{} ↑{} ↓{}", uncommitted, ahead, behind)
```

**After:**
```rust
t!("git.dirty", uncommitted = uncommitted, ahead = ahead, behind = behind)
```

### 8.2 Git Status Formatter Example
**File:** `src/ui/git_status_formatter.rs`

```rust
use crate::core::git::GitStatus;
use rust_i18n::t;

pub fn format_git_status(status: &GitStatus) -> String {
    match status {
        GitStatus::Clean => t!("git.clean"),
        GitStatus::Dirty { uncommitted, ahead, behind } => {
            if *uncommitted == 0 && *ahead == 0 && *behind == 0 {
                t!("git.clean")
            } else {
                t!("git.dirty",
                   uncommitted = uncommitted,
                   ahead = ahead,
                   behind = behind)
            }
        }
        GitStatus::Conflict => t!("git.conflict"),
        GitStatus::Error(_) => t!("git.error"),
    }
}
```

---

## 9. Testing Requirements

### 9.1 Unit Tests
Tests never install a locale (§2.3). A locale-dependent expectation is stated
either through an explicit locale argument or through a locale-explicit
formatter.

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_status_bar_english() {
        let label = t!("status_bar.open", locale = "en");
        assert_eq!(label, "Open");
    }

    #[test]
    fn test_status_bar_german() {
        let label = t!("status_bar.open", locale = "de");
        assert_eq!(label, "Öffnen");
    }

    // A missing German entry and an explicit unsupported locale must both
    // resolve from English without installing a process-global test locale.

    #[test]
    fn test_git_status_formatting_is_locale_dependent() {
        assert_eq!(format_git_status(&GitStatus::Clean, "en"), "Git: Clean");
        assert_eq!(format_git_status(&GitStatus::Clean, "de"), "Git: Sauber");
    }

    #[test]
    fn test_git_status_symbols_remain_invariant() {
        let status = GitStatus::Dirty { uncommitted: 3, ahead: 2, behind: 1 };
        assert_eq!(format_git_status(&status, "en"), "Git: *3 ↑2 ↓1");
        assert_eq!(format_git_status(&status, "de"), "Git: *3 ↑2 ↓1");
    }
}
```

Tests that exercise the render or label path without a locale parameter assert
the English catalogue content as a literal expectation. A literal expectation is
required; an expectation computed through `t!` would also accept a hard-coded
production string and is therefore not evidence.

These tests detect hard-coded non-English strings but do not detect hard-coded
English strings in those render or label paths.

### 9.2 Integration Tests
- Load config with `language = "de"` → Verify the startup sequence installs `de`
- Load config without `[locale]` section → Verify fallback to English
- Unknown or malformed language → Verify a warning and effective English
  configuration before the single locale installation, including the locale
  passed to explicit-locale leaf formatters
- Verify missing German keys fall back to English from both library and binary
  crate roots, without tests installing a process-global locale
- Compare the flattened leaf-key sets of the checked-in English and German
  catalogues in a required integration test. Prove rejection of a missing or
  extra key in either language with isolated in-memory fixture variants; keep
  production catalogues and process-global locale unchanged.

---

## 10. Future Considerations

### 10.1 Runtime Language Switching
A language change requires a restart. `config.toml` is already observed at
runtime, but the `ConfigChanged` handler reevaluates only `theme.file`
(90-application-lifecycle.md, Scope Boundary), and §2.3 forbids reinstalling the
locale after startup.

Any future runtime language-switching implementation requires every
text-producing path to
receive the locale as an explicit value, not resolve it ambiently. Reinstalling
the process-global locale at runtime is not an acceptable implementation,
because it reintroduces the ambient state that §2.3 removes.

## 12. Translation File Reference

### 12.1 English (`locales/en.yml`)
See `locales/en.yml`.

### 12.2 German (`locales/de.yml`)
See `locales/de.yml`.

### 12.3 Translation Guidelines (`locales/README.md`)
```markdown
# Translation Guidelines

## General Rules
1. Keep translations concise (UI space is limited)
2. Maintain consistent terminology across all strings
3. Preserve technical symbols (*, ↑, ↓, ·) unchanged
4. Do not translate keyboard shortcuts (^O, Esc, etc.)
5. Use formal "Sie" in German (not informal "du")

## Variable Placeholders
- Format: `%{variable_name}`
- Example: `"Git: *%{uncommitted} ↑%{ahead} ↓%{behind}"`
- Do not translate variable names, only surrounding text

## Testing
- After editing, run: `cargo test i18n`
- Verify UI rendering with: `sinota --log-level debug`
```

---

## 13. Acceptance Criteria

### AC-I18N-1: Configuration Loading
- [ ] Config file supports `[locale]` section with `language` field
- [ ] Missing `[locale]` section defaults to English
- [ ] Invalid language code logs warning and falls back to English

### AC-I18N-2: English Translation
- [ ] All UI strings in `src/ui/status_bar.rs` are translatable
- [ ] All UI strings in `src/ui/workspace_switcher.rs` are translatable
- [ ] Git status formatting uses i18n

### AC-I18N-3: German Translation
- [ ] All English strings have German equivalents in `locales/de.yml`
- [ ] Setting `language = "de"` displays German UI
- [ ] Symbols and shortcuts remain invariant

### AC-I18N-4: Fallback Mechanism
- [ ] Missing translation keys show English fallback
- [ ] The required `cargo test` gate rejects missing or extra flattened keys
      between the checked-in English and German catalogues
- [ ] Debug and release translation lookups retain the ordinary fallback path
      without added per-key diagnostics or runtime catalogue scans
- [ ] Unknown configured languages warn and select English for ambient and
      explicit-locale translations without changing the config file

### AC-I18N-5: Core Separation
- [ ] Core error messages remain English
- [ ] No i18n dependencies in `src/core/` (except `i18n.rs`)
- [ ] Git status formatting moved to UI layer

### AC-I18N-6: Testing
- [ ] Unit tests verify English and German translations
- [ ] Integration tests verify config-based language selection
- [ ] Tests verify fallback behavior

### AC-I18N-7: Documentation
- [ ] `README.md` updated with i18n section
- [ ] `config.example.toml` includes `[locale]` section
- [ ] `locales/README.md` provides translation guidelines

### AC-I18N-8: Single Locale Installation
- [x] `rust_i18n::set_locale` is called only from `init_i18n`
- [x] `init_i18n` has exactly one caller, in the startup sequence
- [x] No test installs a locale
- [x] Locale-dependent assertions use an explicit locale argument or a
      locale-explicit formatter
- [x] The listed leaf formatters (§2.3) take the locale as a parameter
- [x] A repository check enforces the two preceding invariants mechanically
- [x] The full suite passes under the parallel default `cargo test`

---

## 15. References

- **rust-i18n Documentation:** https://github.com/longbridgeapp/rust-i18n
- **ISO 639-1 Language Codes:** https://en.wikipedia.org/wiki/List_of_ISO_639-1_codes
- **TOML Specification:** https://toml.io/en/
