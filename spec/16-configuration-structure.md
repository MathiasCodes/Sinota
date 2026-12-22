# Configuration Structure

## Depends on
- `40-rendering-pipeline.md` (visual rendering constants)
- `90-application-lifecycle.md` (startup sequence)

## 1. Goals & Non-Goals

### Goals
- Define a centralized configuration structure for all configurable values
- Provide sensible defaults for all configuration options
- Enable future extension without breaking changes
- Replace scattered constants with a single source of truth
- Support runtime configuration changes (where applicable)

### Non-Goals
- Environment variable overrides (deferred to future phase)
- User-facing configuration UI (deferred to future phase)
- Hot-reloading of configuration (deferred to future phase)

---

## 2. Configuration Structure

### 2.1 Top-Level Structure
`AppConfig` has nine top-level groups. Each group accepts partial configuration;
missing groups and fields use their defaults. Global configuration is loaded
from `config.toml` as specified in `spec/15-configuration.md`.

```rust
pub struct AppConfig {
    pub visual: VisualConfig,
    pub editor: EditorConfig,
    pub reload: ReloadConfig,
    pub theme: ThemeSelectionConfig,
    pub persistence: PersistenceConfig,
    pub git: GitConfig,
    pub locale: LocaleConfig,
    pub tasks: TasksConfig,
    pub links: LinksConfig,
}
```

### 2.2 Visual Configuration
Controls visual appearance and rendering behaviour. `VisualConfig` contains
the current settings for date and page headers, text and selection colours,
split-view styling, heading levels, code blocks, tables, overlays, inline code
and images, task status, callout blocks, horizontal rules, parent-focus
connectors, link and
tag styling, backlinks, info boxes, and video prefixes. Link scheme symbols
live in `links` (`spec/15-configuration.md` §3.12). See
`spec/81-journal-date-header.md` for date-header details and `config.example.toml`
for the complete field inventory. Detailed feature settings are specified by
their respective feature specs.

Selected-field structural excerpt (not a complete definition of `VisualConfig`):

```rust
pub struct VisualConfig {
    /// Date header configuration
    pub date_header: DateHeaderConfig,

    /// Background color for selection highlight
    pub selection_bg: Color,

    /// Indentation width in spaces
    pub indent_width: usize,

    /// Standard bullet prefix for list items
    pub standard_bullet: String,

    /// Bullet prefix for collapsed blocks
    pub collapsed_bullet: String,

    /// Number of rows to keep visible above cursor before scrolling
    pub scrolloff_top: usize,

    /// Number of rows to keep visible below cursor before scrolling
    pub scrolloff_bottom: usize,

    /// Heading configuration for levels 1-4
    pub heading: HeadingLevelsConfig,
}
```

The nested visual settings are deliberately not reproduced here; see their
canonical feature specifications and the repository's `config.example.toml`.

### 2.3 Editor Configuration
Controls editor behavior and performance:

Selected-field structural excerpt (not a complete definition of `EditorConfig`):

```rust
pub struct EditorConfig {
    /// Auto-save idle timeout in seconds
    pub auto_save_idle_seconds: u64,

    /// Viewport wrap margin (pixels from edge)
    pub viewport_wrap_margin: u16,

    /// Minimum wrap width
    pub min_wrap_width: usize,

    /// Undo coalesce window in milliseconds
    pub coalesce_window_ms: u64,

    /// Maximum number of quick-open results
    pub quick_open_max_results: usize,
}
```

### 2.4 Reload Configuration
Controls automatic file reload behavior:

Selected-field structural excerpt (not a complete definition of `ReloadConfig`):

```rust
pub struct ReloadConfig {
    /// Whether automatic reload is enabled
    pub enabled: bool,

    /// Whether to reload automatically without prompting
    /// (Currently always true; prompting not implemented)
    pub auto_reload: bool,

    /// Debounce time in milliseconds for file change events
    pub debounce_ms: u64,
}
```

### 2.5 Persistence Configuration
Controls file storage layout and organization, including journal and page
directories, journal title formatting, pasted image assets, deletion,
move-to-workspace placeholder behaviour, and `.gitignore` handling. The code
structure also includes `DeleteConfig` and `MoveToWorkspaceConfig` nested
settings.

Selected-field structural excerpt (not a complete definition of `PersistenceConfig`):

```rust
pub struct PersistenceConfig {
    /// Directory for journal files (relative to workspace root)
    pub journal_directory: String,

    /// When true, journals are stored in year subdirectories (journals/YYYY/)
    pub journal_year_subdir: bool,

    /// Display name template for journal pages (strftime format)
    /// Example: "%Y-%m-%d" -> "2025-12-28"
    pub journal_title_template: String,

    /// Directory for normal pages (relative to workspace root)
    pub pages_directory: String,

    pub assets_directory: String,
    pub delete: DeleteConfig,
    pub move_to_workspace: MoveToWorkspaceConfig,
    pub respect_gitignore: bool,
}
```

`AppConfig` also has `ThemeSelectionConfig` (`theme.file`), `GitConfig`,
`LocaleConfig`, and `TasksConfig`; see `config.example.toml` and the relevant
feature specifications for their detailed fields.

---

## 3. Default Values

### 3.1 Visual Defaults
- `date_header`: spacing above 2 and below 0; separator above enabled, below
  disabled; separator character `─`; Standard FIGlet style; default foreground,
  no background, default separator colour; left alignment, zero padding, and
  format `{YYYY}-{MM}-{DD}`. See `spec/81-journal-date-header.md` DH1.
- `text_color`: `None` (terminal default foreground)
- `selection_bg`: RGB `[40, 40, 40]`
- `indent_width`: `2`
- `standard_bullet`: `"• "`
- `collapsed_bullet`: `"▶ "`
- `scrolloff_top`: `4`
- `scrolloff_bottom`: `4`
- `heading`: H1/H2/H3/H4 spacing above `1/1/0/0` and below `0` for all;
  H1/H2 are bold blue/green with separators above and below (H1), or below
  only (H2); H3 is bold green with no separators; H4 is bold default-colour
  with no separators. Detailed styling is in `config.example.toml`.
- `callouts`: per kind (`note`, `tip`, `important`, `warning`, `caution`) a
  localised default label, symbol, colour, no text colour and the bar style
  (`border_style = "None"`); see `spec/60-content-formatting.md` §3.4B.5.

### 3.2 Editor Defaults
- `auto_save_idle_seconds`: `5`
- `viewport_wrap_margin`: `10`
- `min_wrap_width`: `10`
- `coalesce_window_ms`: `1000`
- `quick_open_max_results`: `20`
- `max_loaded_days`: `30`
- `auto_indent_after_heading_enter`: `true`
- `task_status_auto_fold`: `true`
- `smart_quotes`: `"off"` (`spec/190-typographic-quotes.md`)

### 3.3 Reload Defaults
- `enabled`: `true`
- `auto_reload`: `true`
- `debounce_ms`: `100`

### 3.4 Persistence Defaults
- `journal_directory`: `"journals"`
- `journal_year_subdir`: `false`
- `journal_title_template`: `"%Y-%m-%d"`
- `pages_directory`: `"pages"`
- `assets_directory`: `"assets"`
- `delete.strategy`: `system_trash_auto`
- `move_to_workspace.retained_page_message`: empty string
- `respect_gitignore`: `true`

### 3.5 Other Group Defaults
- `theme.file`: `"theme.toml"`
- `git`: enabled; poll interval `60` seconds; auto-pull enabled; commit message
  `"Update from Sinota"`; autosave commit/push disabled; network timeout `30`
  seconds.
- `locale.language`: `"en"`
- `tasks`: enabled; page title `"Tasks"`.
- `links.schemes`: empty; the built-in schemes and symbols (`http`/`https`
  `🌐`, `mailto` `✉`, `tel` `☎`) apply without an entry
  (`spec/15-configuration.md` §3.12).

---

## 4. Integration Points

### 4.1 Startup Sequence
Configuration is loaded first from `config.toml` (or defaults), followed by
command-line overrides. Startup then loads workspace state and resolves normal
workspace startup versus first-run selection before creating the selected
workspace directory. Once the workspace is known, Sinota loads workspace-local
UI state, validates content roots and participating Git roots, and completes
the startup Git batch before loading the document from the resulting disk
state. The full dependency-aware order is specified in
`spec/90-application-lifecycle.md` §2.1.

### 4.2 Renderer Integration
The `ViewportRenderer` receives a reference to `VisualConfig`:

```rust
pub struct ViewportRenderer<'a> {
    // ... existing fields ...
    config: &'a VisualConfig,
}
```

This allows the renderer to access:
- `config.indent_width` instead of `INDENT_WIDTH` constant
- `config.standard_bullet` instead of `BULLET_PREFIX` constant
- `config.collapsed_bullet` for collapsed blocks
- `config.selection_bg` instead of `SELECTION_BG` constant
- `config.heading` instead of `default_heading_spacing()` function
- `config.scrolloff_bottom` instead of `SCROLLOFF_BOTTOM` constant

### 4.3 Main Loop Integration
The main loop uses `EditorConfig` for behavior:

```rust
fn effective_wrap_width(term_width: u16, config: &EditorConfig) -> usize {
    let width = term_width.saturating_sub(config.viewport_wrap_margin) as usize;
    width.max(config.min_wrap_width)
}
```

---

## 7. Testing Requirements

### 7.1 Unit Tests
- Default configuration values are correct
- Custom configuration values can be set
- Configuration structure is cloneable and debuggable

### 7.2 Integration Tests
- Renderer uses configuration values correctly
- Main loop uses configuration values correctly
- Configuration changes affect behavior as expected

---

## 9. References

- `spec/40-rendering-pipeline.md` — Rendering constants and behavior
- `spec/90-application-lifecycle.md` — Startup sequence
- `spec/15-configuration.md` — Configuration model and defaults
