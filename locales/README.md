# Translation Guidelines

This directory contains translation files for Sinota's user interface.

## General Rules

1. **Keep translations concise** — UI space is limited, especially in the status bar
2. **Maintain consistent terminology** — Use the same terms across all strings
3. **Preserve technical symbols** — Do not translate symbols like `*`, `↑`, `↓`, `·`
4. **Do not translate keyboard shortcuts** — Keep shortcuts like `^O`, `Esc`, `Alt+P` unchanged
5. **Use formal language** — In German, use formal "Sie" (not informal "du")

## Variable Placeholders

- **Format:** `%{variable_name}`
- **Example:** `"Git: *%{uncommitted} ↑%{ahead} ↓%{behind}"`
- **Important:** Do not translate variable names, only the surrounding text

## File Structure

Each language has its own YAML file:

- `en.yml` — English (fallback language)
- `de.yml` — German
- Add more languages as needed

## Translation Keys

Translation keys are organized hierarchically:

```yaml
status_bar:
  link_prefix: "Link: "
  link_hint_open: "(Press 'o' to open)"

git:
  clean: "Git: Clean"
  dirty: "Git: %{parts}"

errors:
  path_required: "Path is required"

commands:
  short:
    move_up: "Move Up"
    undo: "Undo"
  long:
    move_up: "Move cursor up one line"
    undo: "Undo last change"

modifiers:
  ctrl: "Ctrl"
  alt: "Alt"
  shift: "Shift"
```

### Command Description Structure

Command descriptions are organized in two levels:

- **`commands.short.*`** — Short descriptions for status bar (max 15 characters)
  - Used in status bar hints and compact displays
  - Should be concise, 1-2 words
  - Examples: "Move Up", "Undo", "Copy"

- **`commands.long.*`** — Long descriptions for command list dialog
  - Used in the `?` keymap help dialog
  - Should be descriptive, full sentence
  - Examples: "Move cursor up one line", "Undo last change"

### Naming Conventions

Translation keys use **snake_case** and follow these patterns:

1. **Navigation commands:** `move_*`, `select_*`, `navigate_*`
   - Examples: `move_up`, `move_word_left`, `select_next_block`

2. **Editing commands:** `insert_*`, `delete_*`, `replace_*`
   - Examples: `insert_text`, `delete_backward`, `replace_selection`

3. **Block operations:** `split_*`, `indent_*`, `outdent_*`
   - Examples: `split_block`, `indent_multi_block_selection`

4. **Selection commands:** `extend_*`, `copy_*`, `cut_*`, `paste_*`
   - Examples: `extend_selection_left`, `copy_block_selection`

5. **Mode switching:** `enter_*`, `clear_*`, `toggle_*`
   - Examples: `enter_selection_mode`, `toggle_block_collapse`

6. **App actions:** `open_*`, `quit`
   - Examples: `open_quick_open`, `open_workspace_switcher`

7. **Git commands:** `git_*`
   - Examples: `git_commit`, `git_pull_rebase`

### Modifier Key Localization

Modifier keys are localized separately:

- **`modifiers.ctrl`** — "Ctrl" (English) / "Strg" (German)
- **`modifiers.alt`** — "Alt" (invariant)
- **`modifiers.shift`** — "Shift" (English) / "Umschalt" (German)

**Note:** Modifier key symbols in shortcuts (e.g., `^` for Ctrl) remain invariant.

## Adding a New Language

1. Copy `en.yml` to `{language_code}.yml` (e.g., `fr.yml` for French)
2. Translate all strings to the target language
3. Preserve variable placeholders (`%{variable_name}`)
4. Keep symbols and shortcuts unchanged
5. Test the translation by setting `language = "{language_code}"` in `config.toml`

## Testing Translations

After editing translation files:

1. **Build:** `cargo build`
2. **Run the full test suite:** `cargo test` (includes the English/German catalogue
   key-parity test; a missing or extra translation key fails the test)
3. **Manual testing:** Set `language = "de"` in `config.toml` and start Sinota

## Supported Languages

- **English (`en`)** — Default fallback language
- **German (`de`)** — Full translation available

## Fallback Behavior

- If a translation key is missing in the configured language, Sinota falls back to English
- If a translation key is missing in English (should never happen), the key name is displayed
- Missing-key logging while using the app is not part of the fallback behavior.
  The `cargo test` catalogue key-parity gate compares the checked-in English and
  German keys; `cargo build` alone does not run it. It cannot identify a key
  missing from both catalogues or every key assembled dynamically by code.

## Notes

- **Symbols remain invariant:** `*`, `↑`, `↓`, `·` are not translated
- **Keyboard shortcuts remain invariant:** `^O`, `Esc`, `Alt+P` are not translated
- **Core error messages remain English:** Only UI strings are translated
- **Git status formatting:** Moved to UI layer for proper i18n support

