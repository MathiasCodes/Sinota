# Configuration File Loading

## Depends on
- `16-configuration-structure.md` (AppConfig structure)
- `90-application-lifecycle.md` (startup sequence)
- `97-workspace-management.md` (workspace state)

## 1. Goals & Non-Goals

### Goals
- Load configuration from `$HOME/sinota/config.toml`
- Support all existing configuration options
- Allow partial configuration (missing values use defaults)
- Graceful error handling (fallback to defaults on errors)
- TOML format for human-readable configuration
- Allow the user to open the effective global `config.toml` for editing from
  inside Sinota
- Load keymap bindings from a separate `keymap.toml` file
- Load visual color overrides from a selectable theme file in the same config directory
- Support configurable page-delete strategy with safe defaults
- Support configurable Tasks Overview page settings

### Non-Goals
- Configuration validation (clamping, range checks)
- Saving configuration to file
- CLI flags for config path (`--config <path>`)
- Environment variable overrides
- Workspace path configuration in config file (use workspace state instead)
- Keymap hot-reload during runtime
- Hot-reload during runtime for `keymap.toml`
- Full hot-reload during runtime for all `config.toml` fields

---

## 2. Configuration File Location

### 2.1 Global Configuration Path
The global configuration file follows platform standards:

**Linux/macOS:**
- **Primary:** `$XDG_CONFIG_HOME/sinota/config.toml`
- **Fallback:** `$HOME/.config/sinota/config.toml` (if `XDG_CONFIG_HOME` not set)

**Windows:**
- **Primary:** `%APPDATA%\sinota\config.toml`
- Typically: `C:\Users\<username>\AppData\Roaming\sinota\config.toml`

**Ultimate Fallback:** `./config.toml` (if no environment variables set)

### 2.2 Keymap Configuration Path
Keybindings are configured in a separate TOML file alongside the global config.

**Linux/macOS:**
- **Primary:** `$XDG_CONFIG_HOME/sinota/keymap.toml`
- **Fallback:** `$HOME/.config/sinota/keymap.toml` (if `XDG_CONFIG_HOME` not set)

**Windows:**
- **Primary:** `%APPDATA%\\sinota\\keymap.toml`

**Ultimate Fallback:** `./keymap.toml` (if no environment variables set)

If the file does not exist, Sinota uses the built-in standard keymap.

### 2.3.1 Workspace Mount Configuration
Workspace-local Markdown directory mounts are configured separately from the
global config file:

- **Location:** `<workspace>/.sinota/mounts.toml`
- **Format:** TOML
- **Scope:** Active workspace only
- **Spec:** `spec/147-mountable-markdown-directories.md`

Example:

```toml
version = 1

[mounts.kb]
path = "~/notes/knowledge"
```

This file is workspace-local configuration rather than UI state. Missing
`mounts.toml` means the workspace has no mounted Markdown directories. General
general workspace-specific config merging is not supported; mount configuration
is a separate, special-purpose file.

### 2.4 Theme Configuration Path
Visual color overrides are configured in a separate TOML file alongside the
global config.

**Linux/macOS:**
- **Primary default:** `$XDG_CONFIG_HOME/sinota/theme.toml`
- **Fallback default:** `$HOME/.config/sinota/theme.toml` (if `XDG_CONFIG_HOME` not set)

**Windows:**
- **Primary default:** `%APPDATA%\\sinota\\theme.toml`

**Ultimate Fallback:** `./theme.toml` (if no environment variables set)

The effective theme file name is controlled by `theme.file` in `config.toml`.

Rules for `theme.file`:
- default value: `"theme.toml"`
- MUST accept only a file name, not a relative or absolute path
- MUST reject values containing `/`, `\\`, `..`, drive prefixes, or path traversal
- MUST resolve relative to the same config directory that contains `config.toml`
- if invalid, Sinota MUST ignore the configured value, warn, and fall back to
  `theme.toml`

If the effective theme file does not exist, Sinota uses only the colors from
defaults and `config.toml`.

### 2.5 File Discovery
On startup, the application:
1. Determines global config file path using `get_global_config_path()`
2. Checks if file exists
3. If exists: Load and parse
4. If not exists: Use default configuration (no error)
5. Loads `keymap.toml` from the keymap path (if present)
6. Resolves the effective theme file from `theme.file`
7. Loads the resolved theme file (if present) and applies color overrides on
   top of the already loaded visual configuration

### 2.6 Opening The Global Config File
Sinota exposes an application command `OpenConfigFile` that targets the same
effective global config path returned by `get_global_config_path()`.

Behavior:
- The command MUST create the parent config directory if it does not yet exist.
- The command MUST create a `config.toml` file if it does not yet exist.
- A newly created file MUST contain a short comment stub that links to the
  repository's `config.example.toml`.
- The GitHub repository blob base URL used for that link SHOULD live in one
  central source location so later repository renames need only one update.
- The command MUST then launch that file in an external editor/viewer flow
  without blocking the TUI event loop.
- On Linux, Sinota MUST attempt a desktop opener flow for the file, trying
  `gio open <path>` and then `xdg-open <path>`.
- On Windows, Sinota MUST first ask the system shell to open the file with the
  user's registered default application for `.toml` when available, and MUST
  fall back to `notepad.exe <path>` if that launcher path fails.
- If the launch fails, Sinota MUST keep running and surface a persistent error
  alert instead of crashing.
- `OpenConfigFile` MAY intentionally have no built-in default key binding and
  still remain executable through the Command List.

---

## 3. Configuration File Format

### 3.1 TOML Structure
The configuration file uses TOML format with nested sections matching the `AppConfig` structure.

**Representative valid TOML example (`config.toml`; fields are optional):**
```toml
# Sinota Global Configuration File
# Location: ~/.config/sinota/config.toml (Linux/macOS)
#           %APPDATA%\sinota\config.toml (Windows)
# All values are optional - missing values use defaults

[visual]
indent_width = 2
standard_bullet = "• "
collapsed_bullet = "▶ "
selection_bg = [40, 40, 40]  # RGB values (0-255)
text_color = "Default"
scrolloff_top = 4
scrolloff_bottom = 4

[visual.horizontal_rule]
color = "DarkGray"

[visual.parent_focus_connector]
color = [90, 90, 90]

[visual.info_boxes.alerts]
position = "top_right"  # top_left, top_right, bottom_left, bottom_right

[visual.info_boxes.link_target]
position = "bottom_right"  # top_left, top_right, bottom_left, bottom_right
color = [0, 255, 255]      # RGB color for Link-Target Box text/border/title

[visual.inline_images]
enabled = true
# Soft cap on image height as a fraction of the visible viewport.
# Range 0.1..=1.0. Width is bounded by the available content width.
max_viewport_height_fraction = 0.75

[visual.task_status.todo]
keyword_bold = true
keyword_italic = false
keyword_dim = false
keyword_color = "Yellow"
text_color = "Default"

[visual.task_status.doing]
keyword_bold = true
keyword_italic = false
keyword_dim = false
keyword_color = "Cyan"
text_color = "Default"

[visual.task_status.done]
keyword_bold = true
keyword_italic = false
keyword_dim = false
keyword_color = "Green"
text_color = "Gray"

[locale]
language = "en"

[tasks]
enabled = true
page_title = "Tasks"

[links.schemes]
onenote = "📓"

[visual.date_header]
spacing = { above = 2, below = 0 }
separator_above = true
separator_below = false
separator_char = "─"
ascii_art_style = "Standard"
alignment = "Left"
padding = 0
date_format = "{YYYY}-{MM}-{DD}"

[visual.page_header]
spacing = { above = 1, below = 0 }
separator_above = false
separator_below = true
separator_char = "─"
ascii_art_style = "None"
alignment = "Left"
padding = 0

[visual.code_block]
border_style = "Rounded"
show_line_numbers = true
show_language_label = true
syntax_theme = "Solarized (dark)"

[visual.overlays]
border_style = "Rounded"

# When background_color is set for multi-line code blocks, the color fills only
# the code-block interior. It starts at the inner left edge of the block
# container and extends through the full inner width, including trailing space
# before the right border when borders are enabled.

[visual.backlinks]
enabled = true
sort_order = "Alphabetical"  # Alphabetical, MostRecent

# Heading levels use nested tables, not an array.
[visual.heading.h1]
above = 1
below = 0

[visual.heading.h2]
above = 1
below = 0

[visual.heading.h3]
above = 0
below = 0

[visual.heading.h4]
above = 0
below = 0

[editor]
auto_save_idle_seconds = 5
viewport_wrap_margin = 10
min_wrap_width = 10
coalesce_window_ms = 1000
quick_open_max_results = 20
auto_indent_after_heading_enter = true
task_status_auto_fold = true
smart_quotes = "off"  # off, de, en

[reload]
enabled = true
auto_reload = true
debounce_ms = 100

[theme]
file = "theme.toml"

[git]
enabled = true
poll_interval_seconds = 60
auto_pull_on_load = true
commit_message = "Update from Sinota"
auto_commit_push_on_autosave = false
network_timeout_seconds = 30

[persistence]
# Directories are relative to workspace root
journal_directory = "journals"
journal_year_subdir = false
# Display-only template for journal page titles in the UI.
# Does not affect journal page key lookup or filename format.
journal_title_template = "%Y-%m-%d"
pages_directory = "pages"

[persistence.move_to_workspace]
# Optional custom placeholder message for retained source pages.
# When unset, Sinota uses a localized built-in default.
retained_page_message = ""

[persistence.delete]
# Strategy: "system_trash_auto" (default) or "hard_delete"
strategy = "system_trash_auto"
```

### 3.2 Workspace Directory Resolution
The workspace directory is determined by the workspace state file
(`workspaces.toml`). See `spec/97-workspace-management.md`.

1. **From state:** If `last_opened` is set, use that path
2. **Fallback:** If not set, use `$HOME/sinota/` (or `%USERPROFILE%\\sinota\\` on Windows)
3. **Ultimate fallback:** If `HOME`/`USERPROFILE` not set, use `./sinota/`

**Persistence directories are relative to workspace root:**
- Journals: `<workspace>/journals/`
- Pages: `<workspace>/pages/`
- Logs: `<workspace>/.sinota/log/`

**Example:**
```toml
[persistence]
journal_directory = "journals"  # → <workspace>/journals/
pages_directory = "pages"        # → <workspace>/pages/
```

### 3.3 Git Configuration Notes

The optional Git integration settings live under `[git]`.

- `commit_message` defines the commit message template reused by both the
  manual Git commit command and any autosave-triggered Git commit/push flow.
- `auto_commit_push_on_autosave` (default: `false`) enables an opt-in behavior
  where each successful autosave schedules a background Git commit followed by
  a push for every active content root that is a Git repository.
- When `auto_commit_push_on_autosave` is `false`, autosave behavior remains
  unchanged and performs only file persistence.
- Git integration is content-root-aware: the active workspace root and every
  configured mount root participate independently when they are Git
  repositories. Non-Git roots are skipped silently.
- `auto_pull_on_load` applies to every participating Git content root.
- `network_timeout_seconds` (default: `30`) sets a per-root timeout for Git
  network operations (fetch/push/pull fetch), including external `git` CLI
  calls used for SSH remotes. Timeout failures are surfaced through normal
  Git alert/log handling.
- Sinota's automatic `.gitignore` maintenance remains workspace-root-only and
  MUST NOT create or update `.gitignore` files inside mount roots.

### 3.4 Partial Configuration
Users can specify only the values they want to change. Missing values use defaults.

**Example (minimal config):**
```toml
[editor]
auto_save_idle_seconds = 10

[persistence]
journal_year_subdir = true
```

All other values use `AppConfig::default()`.

### 3.5 Page Delete Strategy Configuration

Delete behavior is configured under `[persistence.delete]`:

```toml
[persistence.delete]
strategy = "system_trash_auto"
```

### 3.6 Move-To-Workspace Placeholder Configuration

Placeholder-page behavior for the move-to-workspace command is configured under
`[persistence.move_to_workspace]`:

```toml
[persistence.move_to_workspace]
retained_page_message = ""
```

Rules:
- `retained_page_message` is optional and defaults to the empty string.
- Empty string means: use Sinota's localized built-in default message.
- Non-empty string is used verbatim as the placeholder block text for retained
  source pages after a move-to-workspace command.
- The built-in default message MUST include the submitted target workspace path.

### 3.7 Keymap Configuration File

Keybindings are configured in a separate `keymap.toml` file. The file is
**command-centric**: users assign one or more keys to a command instead of
defining low-level binding rows one by one.

> **Rationale:** Keymap config lives in a dedicated `keymap.toml` separate from `config.toml`. Mixing keymap into the main config section was rejected (maintainability and clarity loss). The command-centric model (users configure commands, not binding rows) was chosen — the binding-row model was rejected as it did not solve duplicate-display problems and exposed internal key names to users. Backward compatibility with the old `base`/`[[bindings]]` format was rejected (pre-release product, unnecessary complexity during core redesign).

**Example `keymap.toml`:**
```toml
[keymap]
disable_defaults = false

[commands.open_quick_open]
keys = ["Ctrl+P"]

[commands.open_help]
keys = ["F1", "?"]

[commands.select_prev_block]
keys = ["Up", "k"]

[commands.select_next_block]
keys = ["Down", "j"]

[commands.open_actionable_target]
keys = ["Ctrl+O"]

[commands.git_commit]
keys = ["Ctrl+K g c"]
```

Rules:
- `disable_defaults = false` keeps the built-in standard keymap active.
- `disable_defaults = true` disables all built-in key assignments; only
  explicitly configured commands remain active.
- `[commands.<command_id>]` identifies a stable command ID.
- `keys = [...]` is the full active key list for that command and replaces the
  built-in defaults of that command.
- Every key string is either one key or a non-empty space-separated key
  sequence. User sequences may contain any finite number of keys; built-in
  standard sequences contain at most three keys.
- `disabled = true` disables the command entirely for the scope of that entry.
- `when = { ... }` narrows the assignment to matching runtime contexts.

Supported `when` filters in v1:
- `mode = ["edit" | "select" | "visual"]`
- `view = ["single" | "journal" | "tasks_overview"]`
- `selection = ["none" | "some"]`
- `has_link = true | false`
- `page_kind = ["normal" | "journal" | "virtual"]`
- `table_editor = "any" | "active" | "inactive"`

If `table_editor` is omitted, it defaults to `"any"`. `"any"` overlaps both
`"active"` and `"inactive"`; the latter two values are mutually disjoint for
conflict checking. A `when` restriction can narrow a command's registry-defined
availability but cannot make that command executable outside its inherent
runtime context.

If a command has no custom entry, its built-in standard keys remain active
unless `disable_defaults = true`.

Keyboard diagnosis:
- `sinota --key-debug` starts a lightweight keyboard diagnosis mode instead of
  the full workspace runtime.
- The utility prints each pressed key as a raw terminal event, Sinota's
  normalized key interpretation, and a `keymap.toml`-ready token string that
  users can reuse in `keys = [...]`.
- The diagnosis mode uses the same keyboard enhancement setup and key
  normalization rules as the main app so reported tokens match runtime
  behavior as closely as possible.

### 3.7.1 Generated Command And Keymap References

Sinota maintains one structured command registry for implemented command IDs,
localized names and descriptions, availability metadata, and built-in standard
key sequences.

- Runtime dispatch, conflict validation, the Command List, status-bar hints,
  and pending-sequence presentation derive from the same effective command and
  keymap data.
- Exactly three committed root artifacts are generated from the registry:
  - `COMMANDS.md` — the complete public registry catalog, ordered by
    `command_id`;
  - `STANDARD_KEYMAP.md` — every standard sequence, context, permanent alias,
    and the separate input-normalization reference, ordered by canonical
    sequence and then `command_id`;
  - `keymap.example.toml` — one valid, commented example entry per configurable
    command, ordered by `command_id`.
- `src/bin/generate_command_references.rs` owns generation. The supported
  commands are:
  - `cargo run --quiet --bin generate_command_references -- --write`
  - `cargo run --quiet --bin generate_command_references -- --check`
- `--check` MUST NOT modify files and MUST fail if an output is missing or stale.
- Output is UTF-8 with Unix line endings, exactly one final newline, stable
  ordering, and no timestamps, host paths, or iteration-order dependence.
- `cargo test generated_command_references_are_fresh -- --test-threads=1`
  generates all three contents in memory and compares them with the committed
  files.
- Generated reference files are committed artifacts. Repository validation MUST
  fail when regenerating them would change the worktree.
- Canonical product specifications under `spec/` remain manually maintained and
  authoritative. They MUST NOT be generated from implementation metadata.
- README and other manually maintained documents link to the generated
  references instead of duplicating default-binding tables.

### 3.6 Theme Configuration File

Visual color overrides are configured in a separate theme file selected by
`theme.file`.
The file mirrors the existing `visual` tree but is limited to color-valued
fields only.

> **Rationale:** The active theme is selected via `theme.file` in `config.toml`, constrained to a plain filename in the same config directory. Arbitrary absolute/relative theme paths were rejected (path traversal, portability, and watcher-complexity costs). Hardcoding to `theme.toml` forever was rejected (blocks multiple user-managed theme presets). Full runtime reload of all `config.toml` fields was rejected (too much lifecycle complexity for the theme-switching goal).

**Example theme file (`theme.toml` by default):**
```toml
[visual]
selection_bg = [38, 41, 44]

[visual.info_boxes.link_target]
color = [131, 165, 152]

[visual.links.page]
color = [196, 167, 255]

[visual.links.block_ref]
color = [214, 176, 255]

[visual.links.external]
color = [147, 209, 255]

[visual.tags]
color = [165, 210, 255]

[visual.date_header]
foreground_color = [235, 219, 178]
background_color = [40, 40, 40]
separator_color = [80, 80, 80]

[visual.page_header]
foreground_color = [250, 189, 47]
background_color = [30, 30, 30]
separator_color = [120, 120, 120]

[visual.heading.h1]
color = [251, 73, 52]

[visual.heading.h1.separator_above]
color = [80, 80, 80]

[visual.heading.h1.separator_below]
color = [251, 73, 52]

[visual.horizontal_rule]
color = [120, 120, 120]

[visual.parent_focus_connector]
color = [90, 90, 90]

[visual.code_block]
background_color = [24, 24, 24]
border_color = [90, 90, 90]
```

Rules:
- the resolved theme file is optional.
- the resolved theme file MUST NOT contain behavior, layout, or non-color visual fields.
- the resolved theme file MAY omit any color fields; omitted fields leave the current
  value unchanged.
- Color values use the same formats as `config.toml`:
  - `"Default"`
  - named colors
  - RGB arrays `[r, g, b]`
- Runtime precedence is:
  1. defaults
  2. `config.toml`
  3. resolved theme file

Allowed field categories in the resolved theme file:
- fields of type `Color`
- fields of type `Option<Color>`

Disallowed field categories in the resolved theme file:
- booleans
- numeric layout values
- strings for behavior or layout
- enums unrelated to color
- style modifiers such as `bold`, `italic`, or `dim`

### 3.7 Theme Validation Behavior

When loading the resolved theme file, Sinota validates the file as a color-only
overlay.

Validation checks:
- unknown fields
- non-color fields present anywhere in the file
- invalid color syntax
- type mismatch on color fields

Error handling:
- if the file cannot be parsed or validated, Sinota ignores the theme file
- colors from defaults and `config.toml` remain active
- warnings MUST identify the file and the reason
- invalid `theme.file` values in `config.toml` MUST be treated like fallback-to-default
  path resolution failures, without blocking startup or runtime editing

### 3.8 Keymap Validation Behavior

When loading `keymap.toml`, Sinota validates entries independently.

Validation checks:
- unknown `command_id`
- invalid key syntax
- empty `keys` lists
- duplicate keys within the same command entry
- unsupported `when` fields
- key conflicts in the same effective context
- strict-prefix conflicts in the same effective context, where one executable
  sequence is a complete prefix of another executable sequence
- conflicts that become identical after modified-letter or sequence-continuation
  case normalization

Error handling:
- syntactically invalid command entries are skipped individually
- valid command entries remain active
- every user entry in a connected identical-sequence or strict-prefix conflict
  set is rejected; file order and `command_id` do not select a winner
- a user entry that conflicts with another command's effective built-in binding
  is rejected and the built-in binding remains active
- rejected entries are treated as absent: their own defaults remain active when
  defaults are enabled and remain unbound when defaults are disabled
- validation is repeated after default restoration until the effective keymap is
  stable and conflict-free
- a conflict inside the built-in standard keymap is a registry/build error, not
  a recoverable user warning
- if the file cannot be parsed at all, Sinota falls back to the built-in
  standard keymap
- warnings MUST identify all conflicting command IDs, the normalized sequence,
  the overlapping context, and the reason

Allowed values:
- `system_trash_auto` (default): move files to the system trash/recycle bin.
  If the trash is unavailable, disabled or fails, the delete fails and
  nothing is removed; there is no fallback to hard delete.
- `hard_delete`: always delete files permanently from disk. Use it on systems
  without a working trash.

Rationale for default:
- Aligns with OS/user expectations when trash is active.
- A deletion is never permanent unless the user configured it explicitly.

### 3.9 Task Status Visual Configuration

Task workflow rendering (`TODO`, `DOING`, `DONE`) is configured under:
- `[visual.task_status.todo]`
- `[visual.task_status.doing]`
- `[visual.task_status.done]`

Each status block defines:
- `keyword_bold` (`bool`) — bold modifier for keyword token
- `keyword_italic` (`bool`) — italic modifier for keyword token
- `keyword_dim` (`bool`) — dim modifier for keyword token
- `keyword_color` (`DateHeaderColor` format) — keyword color
- `text_color` (`DateHeaderColor` format) — task-text color after keyword

Default values:
- `todo`: keyword yellow, task text default terminal color
- `doing`: keyword cyan, task text default terminal color
- `done`: keyword green, task text gray (visually de-emphasized)

### 3.10 Link Visual Configuration

In-document link styling is configured under:
- `[visual.links.page]`
- `[visual.links.block_ref]`
- `[visual.links.external]`
- `[visual.links.markers]`

Each link-style block defines:
- `color` (`Color`) — foreground color for that link type
- `bold` (`bool`) — whether the rendered link text is bold
- `italic` (`bool`) — whether the rendered link text is italic
- `underlined` (`bool`) — whether the rendered link text is underlined

Default values:
- `page`: blue foreground, not bold, not italic, not underlined
- `block_ref`: magenta foreground, italic, not bold, not underlined
- `external`: blue foreground, underlined, not bold, not italic (applies to all
  external links, `spec/60-content-formatting.md` §4.4.2)

Theme interaction:
- the resolved theme file MAY override only `color` within `visual.links.*`
- the resolved theme file MUST NOT override `bold`, `italic`, or `underlined`

Direct link-target marker visibility is configured under:
- `[visual.links.markers]`

The marker-visibility block defines:
- `page_link` (`bool`) - whether direct `[[Page]]` targets keep visible `[[ ]]`
  markers in non-focused display mode
- `block_ref` (`bool`) - whether direct `((block-id))` targets keep visible
  `(( ))` markers in non-focused display mode

Default values:
- `page_link = false`
- `block_ref = false`

Constraints:
- These flags apply only to direct page links and direct block references in
  non-focused blocks
- Focused blocks continue to show raw text with all markers visible regardless
  of these flags
- `[Alias]([[Page]])` and `[Alias](((block-id)))` MUST continue to render only
  the alias text in non-focused blocks regardless of these flags
- the resolved theme file MUST NOT override `visual.links.markers.*`

### 3.11 Tag Visual Configuration

In-document tag styling is configured under:
- `[visual.tags]`

The tag-style block defines:
- `color` (`Color`) — foreground color for `#tag` tokens
- `bold` (`bool`) — whether rendered tags are bold
- `italic` (`bool`) — whether rendered tags are italic
- `underlined` (`bool`) — whether rendered tags are underlined

Default values:
- `tags`: light-blue foreground, bold, not italic, not underlined

Theme interaction:
- the resolved theme file MAY override only `color` within `visual.tags`
- the resolved theme file MUST NOT override `bold`, `italic`, or `underlined`

### 3.12 Link Scheme Configuration

Additional link schemes and the symbols shown before external links are
configured under `[links.schemes]`, a table that maps a URI scheme to a
symbol (`String`):

```toml
[links.schemes]
onenote = "📓"   # recognise onenote: links, show 📓 before them
msteams = ""     # recognise msteams: links, no symbol
mailto = "@"     # override the built-in mailto symbol
```

Built-in entries (effective even when `[links.schemes]` is absent):
- `http = "🌐"`, `https = "🌐"`, `mailto = "✉"`, `tel = "☎"`

Semantics:
- A built-in key (`http`, `https`, `mailto`, `tel`) only sets its symbol;
  `http` and `https` are never detected by the scheme rule.
- Any other key adds its scheme to the scheme rule
  (`spec/60-content-formatting.md` §4.4.2) and sets its symbol. For a scheme
  that is already recognised through `<scheme>://` (for example `ftp`), this
  also recognises forms without `//`.
- Built-in recognition cannot be disabled; an empty string removes only the
  symbol.
- Recognised schemes without an entry show no symbol.
- The symbol is shown in non-focused display mode before bare and
  Markdown-style external links of that scheme; bare e-mail addresses use the
  `mailto` symbol. Video-host links and `{{video URL}}` macros use
  `visual.video_embed_symbol` instead (§3.13).

Validation:
- Keys are case-insensitive and normalised to lower case.
- A key that does not match `[A-Za-z][A-Za-z0-9+.-]*` is ignored with a
  startup Alert Box warning and a Warn-level log event; all other entries stay
  effective.
- If several keys normalise to the same scheme (for example `OneNote` and
  `onenote`), all of them are ignored with the same warning; a built-in entry
  for that scheme keeps its default.
- The value SHOULD be short and terminal-friendly; an empty string is allowed.
- The resolved theme file MUST NOT override `[links.schemes]`.

The former fields `visual.http_link_symbol` and `[visual.links.http]` are no
longer read; Sinota is unreleased, so no migration is provided.

### 3.13 Video Macro Display Configuration

Video macros (`{{video URL}}`) are configured under:
- `visual.video_embed_symbol`

The field defines:
- `video_embed_symbol` (`String`) — symbol shown before `{{video URL}}` macros
  and before `http`/`https` links to recognized video hosts in non-focused
  display mode

Default value:
- `video_embed_symbol = "▶"`

Constraints:
- The configured value SHOULD be short and terminal-friendly
- An empty string is allowed and suppresses the visual prefix
- the resolved theme file MUST NOT override this field

### 3.14 Tasks Overview Configuration

Tasks overview behavior is configured under `[tasks]`:

- `enabled` (`bool`) — enable/disable the Tasks Overview virtual page feature
  (default: `true`).
- `page_title` (`String`) — virtual page title used for:
  - the visible header/title in Tasks Overview mode
  - lookup via `OpenPageByName` and QuickOpen page results
  (default: `"Tasks"`).

Constraints:
- `page_title` is display-oriented but must resolve to a deterministic
  canonical key for lookup.
- No file is created for this virtual page title.

### 3.15 Horizontal Rule Rendering Configuration

Horizontal-rule rendering is configured under `[visual.horizontal_rule]`:

- `color` (`DateHeaderColor` format) — color for blocks whose text is exactly
  `---` in non-focused display mode.

Default value:
- `color = "DarkGray"`

### 3.16 Overlay Info-Box Configuration

Overlay info boxes are configured under:
- `[visual.info_boxes.alerts]`
- `[visual.info_boxes.link_target]`

Each box supports:
- `position` (`InfoBoxPosition`) with allowed values:
  - `top_left`
  - `top_right`
  - `bottom_left`
  - `bottom_right`

Link-Target Box additionally supports:
- `color` (RGB array) for box border/title/content color.
- `visual.overlays.border_style` defines the frame glyph style shared by
  centered overlay dialogs and the `SinglePage` search field.
- `visual.overlays.border_color` optionally overrides the frame foreground
  color shared by centered overlay dialogs and the `SinglePage` search field.
- `visual.overlays.title_color` optionally overrides overlay titles.
- `visual.overlays.muted_text_color` optionally overrides secondary/help text.
- `visual.overlays.focus_color` optionally overrides the focused-field/frame
  emphasis color.
- `visual.overlays.selection_foreground_color` and
  `visual.overlays.selection_background_color` optionally override overlay row
  selection colors.
- `visual.overlays.error_color` optionally overrides inline overlay error text.
- `visual.text_color` defines Sinota's global standard text color for ordinary
  page/stream content and for ordinary overlay text-entry text. When it is
  omitted from TOML, the effective value is `None` and Sinota falls back to
  the terminal default foreground. `null` is not valid TOML syntax.

Semantics:
- `alerts` controls placement of the Warning/Error Alert Box.
- `link_target` controls placement of the Link-Target Box.
- If both boxes resolve to the same corner and both are visible, the Alert Box
  has priority and the Link-Target Box is hidden for that frame.

Default values:
- `alerts.position = "top_right"`
- `link_target.position = "bottom_right"`
- `link_target.color = [0, 255, 255]`

Overlay color fallback semantics:
- If a specific optional overlay color field is omitted from TOML, its
  effective value is `None` and Sinota falls back to the next broader
  overlay/default style instead of leaving the corresponding surface unstyled.
- `title_color` and `focus_color` fall back to `border_color` before terminal
  defaults are used.
- Ordinary overlay text uses the global `visual.text_color` rather than an
  overlay-specific text-color field.
- `muted_text_color`, `error_color`, `selection_foreground_color`, and
  `selection_background_color` may each define their own explicit override
  while otherwise falling back to Sinota's built-in overlay defaults.

### 3.16 Parent Focus Connector Configuration

The Edit-mode parent-to-focus connector is configured under:
- `[visual.parent_focus_connector]`

The connector-style block defines:
- `color` (`Color`) — foreground color for the connector that visually links
  the focused block's ancestor-chain staircase to the root in Edit mode

Default values:
- `color = [90, 90, 90]`

Theme interaction:
- the resolved theme file MAY override only `color` within `visual.parent_focus_connector`

### 3.9 Editor Behavior Flags

The following feature flags live under `[editor]`:

- `auto_indent_after_heading_enter` (`bool`, default `true`)
  - If enabled, pressing `Enter` at end of a heading block auto-indents the
    newly created block by +1 level.
- `task_status_auto_fold` (`bool`, default `true`)
  - If enabled, `Ctrl+T` task-status transitions apply fold actions:
    - `DOING -> DONE`: collapse (when children exist)
    - `DONE -> no status`: expand (when children exist)
- `smart_quotes` (`"off"`, `"de"` or `"en"`, default `"off"`)
  - Selects the style in which typing `"` or `'` in the block editor produces
    typographic quotation marks or the apostrophe; see
    `spec/190-typographic-quotes.md`.

---

## 4. Data Type Mapping

### 4.1 Primitive Types
| Rust Type | TOML Type | Example |
|-----------|-----------|---------|
| `usize` | Integer | `indent_width = 2` |
| `u64` | Integer | `auto_save_idle_seconds = 5` |
| `u16` | Integer | `viewport_wrap_margin = 10` |
| `bool` | Boolean | `enabled = true` |
| `String` | String | `standard_bullet = "• "` |
| `String` | String | `collapsed_bullet = "▶ "` |

### 4.2 Color Type
Colors accept `"Default"`, named colours, or RGB arrays. TOML has no `null`
value; omit optional colour fields to leave them at their defaults.

**TOML:**
```toml
selection_bg = [40, 40, 40]  # RGB(40, 40, 40)
foreground_color = "Default"
```

**Rust:**
```rust
Color::Rgb(40, 40, 40)
// An optional colour is omitted when no override is configured.
```

### 4.3 Enum Types
Enums are serialized as strings:

**BorderStyle:**
```toml
border_style = "Rounded"  # None, Single, Double, Rounded
```

**BacklinksSortOrder:**
```toml
sort_order = "Alphabetical"  # Alphabetical, MostRecent
```

**PageHeaderAlignment:**
```toml
alignment = "Center"  # Left, Center, Right
```

**InfoBoxPosition:**
```toml
position = "top_right"  # top_left, top_right, bottom_left, bottom_right
```

### 4.4 Nested Configuration
Heading configuration is nested by level, not represented as an array:
```toml
[visual.heading.h1]
above = 1
below = 0

[visual.heading.h2]
above = 1
below = 0

[visual.heading.h3]
above = 0
below = 0

[visual.heading.h4]
above = 0
below = 0
```

---

## 5. Error Handling

### 5.1 File Not Found
**Behavior:** Use default configuration, no error message.

**Rationale:** Missing config file is a valid state (first run, user prefers defaults).

### 5.2 Parse Errors
**Behavior:**
1. Print warning to stderr: `Warning: Failed to parse config.toml: <error>`
2. Print hint: `Using default configuration. Check syntax at: <path>`
3. Use default configuration
4. Continue startup normally

**Examples:**
- Invalid TOML syntax
- Type mismatch (e.g., string instead of integer)
- Unknown field (ignored by serde with `#[serde(deny_unknown_fields)]` disabled)

### 5.3 I/O Errors
**Behavior:**
1. Print warning to stderr: `Warning: Could not read config.toml: <error>`
2. Use default configuration
3. Continue startup normally

**Examples:**
- Permission denied
- File locked by another process

### 5.4 Invalid Values
**General behavior:** No universal validation; other parseable values
are accepted unless a field has its own validation rule.

**Exceptions:** `theme.file` follows §2.4 and §5.5; `links.schemes` follows
§3.12; `locale.language` follows
`spec/98-internationalization.md` §4.3. An unsupported configured language is
replaced with `en` in the effective configuration with a startup Alert Box
warning (and a Warn-level log event subject to normal filtering when a log
path exists), without editing `config.toml` or changing locale during runtime.

### 5.5 Theme File Errors
**Missing file:**
- If the effective theme file is the default `theme.toml`: No warning; continue
  with defaults and `config.toml` colors only
- If `theme.file` explicitly selects a valid non-default file name: Print a
  warning to stderr, surface the warning through the Alert Box UX, then
  continue with defaults and `config.toml` colors only

**Read error:**
1. Print warning to stderr: `Warning: Could not read theme file '<path>': <error>`
2. Surface the warning through the Alert Box UX
3. Ignore the resolved theme file
4. Continue startup normally

**Parse or validation error:**
1. Print warning to stderr: `Warning: Failed to parse theme file '<path>': <error>`
2. Surface the warning through the Alert Box UX
3. Ignore the resolved theme file
4. Continue startup normally

**Invalid `theme.file` value:**
1. Print warning to stderr: `Warning: Invalid theme.file '<value>'; falling back to theme.toml`
2. Surface the warning through the Alert Box UX
3. Resolve `theme.toml` in the same config directory
4. Continue startup normally

Runtime reevaluation of `theme.file` and runtime theme reload use the same
warning semantics, except that they do not write to stderr. During runtime,
non-fatal theme/config-reload warnings MUST surface through the Alert Box UX
and MAY also show a short flash message.

**Rationale:** The resolved theme file is an optional override layer and must
never block startup.

---

## 6. Implementation Requirements

### 6.1 Serde Derive
All configuration structs MUST derive `Serialize` and `Deserialize`:

```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default)] pub visual: VisualConfig,
    #[serde(default)] pub editor: EditorConfig,
    #[serde(default)] pub reload: ReloadConfig,
    #[serde(default)] pub theme: ThemeSelectionConfig,
    #[serde(default)] pub persistence: PersistenceConfig,
    #[serde(default)] pub git: GitConfig,
    #[serde(default)] pub locale: LocaleConfig,
    #[serde(default)] pub tasks: TasksConfig,
}
```

This is a selected-field structural excerpt; nested types are defined in the
configuration schema and are not reproduced here.

```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PersistenceConfig {
    pub journal_directory: String,
    pub journal_year_subdir: bool,
    pub journal_title_template: String,
    pub pages_directory: String,
    pub assets_directory: String,
    pub delete: DeleteConfig,
    pub move_to_workspace: MoveToWorkspaceConfig,
    pub respect_gitignore: bool,
}
```

**Key attributes:**
- `#[serde(default)]` on `AppConfig` fields uses each group's `Default` for a
  missing group. `#[serde(default)]` on `PersistenceConfig` uses
  `PersistenceConfig::default()` for omitted members, preserving their
  configured defaults rather than substituting type defaults such as empty
  strings or `false`.
- `#[derive(Serialize, Deserialize)]` — Enable TOML serialization

### 6.2 Custom Deserializers
**Color:**
```rust
// Deserialize Color from an RGB array; TOML does not support null values.
// [40, 40, 40] -> Color::Rgb(40, 40, 40)
// Omitted optional colour field -> None (for Option<Color>)
```

**Implementation:** Use `serde_with` crate or custom deserializer function.

### 6.3 Path Resolution
Workspace path resolution is defined in `spec/97-workspace-management.md`.
Configuration no longer provides `workspace.path`.

```rust
use std::path::PathBuf;

/// Get the global configuration file path (XDG/APPDATA standard).
pub fn get_global_config_path() -> PathBuf {
    // Linux/macOS: XDG_CONFIG_HOME or ~/.config
    #[cfg(not(target_os = "windows"))]
    {
        if let Some(xdg_config) = std::env::var_os("XDG_CONFIG_HOME") {
            return PathBuf::from(xdg_config).join("sinota").join("config.toml");
        }
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join(".config").join("sinota").join("config.toml");
        }
    }

    // Windows: APPDATA
    #[cfg(target_os = "windows")]
    {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return PathBuf::from(appdata).join("sinota").join("config.toml");
        }
    }

    // Ultimate fallback
    PathBuf::from("./config.toml")
}


/// Get the configuration directory (XDG/APPDATA standard).
pub fn get_config_dir() -> PathBuf {
    #[cfg(not(target_os = "windows"))]
    {
        if let Some(xdg_config) = std::env::var_os("XDG_CONFIG_HOME") {
            return PathBuf::from(xdg_config).join("sinota");
        }
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join(".config").join("sinota");
        }
    }

    #[cfg(target_os = "windows")]
    {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return PathBuf::from(appdata).join("sinota");
        }
    }

    PathBuf::from(".")
}

/// Resolve the theme configuration path from the loaded config.
pub fn get_theme_config_path(config: &AppConfig) -> PathBuf {
    let config_dir = get_config_dir();
    let theme_file = validate_theme_filename(&config.theme.file)
        .unwrap_or_else(|| "theme.toml".to_string());
    config_dir.join(theme_file)
}
```

### 6.4 Loading Function
```rust
impl AppConfig {
    /// Load global configuration from file or use defaults.
    ///
    /// # Behavior
    /// - If file exists and parses successfully: Return loaded config
    /// - If file not found: Return default config (no error)
    /// - If parse error: Print warning, return default config
    /// - If I/O error: Print warning, return default config
    ///
    /// # Returns
    /// Always returns a valid AppConfig (never fails)
    pub fn load() -> Self {
        Self::load_from_path(&get_global_config_path())
    }

    /// Load configuration from a specific path.
    fn load_from_path(config_path: &Path) -> Self {
        if !config_path.exists() {
            return Self::default();
        }

        match std::fs::read_to_string(config_path) {
            Ok(contents) => {
                match toml::from_str::<AppConfig>(&contents) {
                    Ok(config) => config,
                    Err(e) => {
                        eprintln!("Warning: Failed to parse config file: {}", e);
                        eprintln!("Using default configuration. Check syntax at: {:?}", config_path);
                        Self::default()
                    }
                }
            }
            Err(e) => {
                eprintln!("Warning: Could not read config file: {}", e);
                Self::default()
            }
        }
    }

}
```

### 6.5 Theme Overlay Loading
The resolved theme file MUST be loaded through a separate theme-specific loader rather than
deserializing into full `AppConfig`.

Implementation requirements:
- Define a theme overlay type that only exposes color fields under `visual`
- All fields in the overlay type MUST be optional
- Applying the overlay MUST mutate only the corresponding color fields in the
  effective visual configuration
- Missing fields in the overlay MUST leave the prior value unchanged
- Invalid or unknown fields MUST cause the theme load to fail without affecting
  the already loaded base configuration
- For `visual.links`, the overlay MUST expose only `color` and MUST reject
  style flags such as `bold`, `italic`, or `underlined`
- For `visual.tags`, the overlay MUST expose only `color` and MUST reject
  style flags such as `bold`, `italic`, or `underlined`

---

## 8. Testing Requirements

### 8.1 Unit Tests
- `test_load_full_config()` — Load complete config file, verify all values
- `test_load_partial_config()` — Load partial config, verify defaults for missing values
- `test_load_missing_file()` — Missing file returns defaults without error
- `test_load_invalid_toml()` — Parse error returns defaults with warning
- `test_get_global_config_path()` — Verify XDG/APPDATA path construction
- `test_color_deserialization()` — RGB arrays and omitted optional colour fields
- `test_enum_deserialization()` — String to enum conversion
- `test_theme_file_name_validation()` — Reject path-like `theme.file` values

### 8.2 Integration Tests
- Create temporary config file, load, verify values used in rendering
- Test command-line override of file configuration
- Create temporary config directory with `config.toml` plus theme files, load,
  verify only color fields are overridden
- Verify invalid resolved theme file is ignored and does not block startup
- Verify missing resolved theme file produces no warning and no changes
- Verify invalid `theme.file` falls back to `theme.toml`
- Verify path-like `theme.file` values are rejected
- Verify hot-reload reapplies changed theme colors at runtime without touching
  behavior configuration

---

## 9. Example Configuration File

A complete example configuration file will be provided as `config.example.toml` in the repository root.

Users can copy this file to:
- **Linux/macOS:** `~/.config/sinota/config.toml`
- **Windows:** `%APPDATA%\sinota\config.toml`

The example file will include comments explaining all options and their defaults.

A complete example theme file will be provided as `themes/theme.example.toml`
in the repository.

---

## 12. References

- `spec/16-configuration-structure.md` — AppConfig structure definition
- `spec/90-application-lifecycle.md` — Startup sequence
- `spec/97-workspace-management.md` — Workspace state and switching
- TOML specification: https://toml.io/en/v1.0.0
