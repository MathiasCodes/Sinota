# 190A — Setting and Quote Typing

Initiative: 190 · Risk: normal (ordinary text insertion through the existing
command path; no persistence or platform-specific code)

## Goal

With `editor.smart_quotes = "de"` or `"en"`, typing `"` in the block editor
produces typographic quotation marks by the rules of spec 190 §3, so German
and English prose gets correct quotes without extra keystrokes.

## Context

- Specs: `spec/190-typographic-quotes.md` §1, §2, §3, TQ1–TQ4, TQ7, TQ8;
  `spec/20-editor-interaction.md` §4.4, §4.7; `spec/15-configuration.md`
  §3.9 Editor Behavior Flags, §5.2; `spec/16-configuration-structure.md`
  §3.2; `spec/70-clipboard-integration.md` §5.5
- Code:
  - `EditorConfig` in `src/core/config/schema.rs`; the flag reaches the
    executor like `task_status_auto_fold` (`src/core/commands/executor/core.rs`,
    `src/app/bootstrap.rs`, `src/app/runtime/workspace_switch.rs`);
    `config.example.toml`.
  - `src/core/commands/editing/text_ops.rs`: in `execute_insert_text`, the
    selection-wrap branch (`selection_wrap_chars`,
    `wrap_active_selection_without_recording`), the skip-over branch and the
    auto-pair branch (`execute_auto_pair_insert`); the pair deletion via
    `auto_pair_matching_closer` in `execute_delete_backward`.
  - The skip-over check compares one byte (`closer as u8`); `“` and `”` are
    three bytes in UTF-8.
- `Command::InsertText` comes only from unmatched keys in Edit mode
  (`src/ui/tui/runtime.rs`); Quick Open, dialogs and the table editor handle
  their own input, so TQ8 holds by construction.

## Acceptance Criteria

1. `smart_quotes` accepts `"off"`, `"de"` and `"en"`, defaults to `"off"`,
   and is documented in `config.example.toml`. An unsupported value is a
   parse error (spec 15 §5.2).
2. With `"off"`, all existing behaviour of `"` and Backspace is unchanged
   (TQ1): Backspace between `„` and `“` deletes one character, and `"`
   before `“` inserts a pair instead of skipping.
3. With `"de"`, every example in spec 190 §3.2 holds, including the skip over
   a straight `"`; with `"en"`, the same examples hold with `“` and `”` (TQ2).
4. With a character selection, `"` wraps it in opener and closer and keeps the
   selection (TQ3).
5. With `"de"` or `"en"`, Backspace with the cursor between an adjacent opener
   and closer deletes both (TQ4).
6. Application paste (`PasteFromClipboard`) of text containing `"` does not
   change it (TQ7).
7. Typing `"` in Quick Open or a dialog inserts `"` with `"de"` (TQ8).

## Tests

- Config: default, the three values and an unsupported value (for example
  `"fr"`) in `src/core/config/tests.rs`.
- Editing: each rule of §3.2 (skip over closer and over straight `"`, pair at
  every kind of opening position, closer alone) and §3.4, for `"de"` and
  `"en"`, next to the auto-pair tests in
  `src/core/commands/tests/editing_tests/insert_and_delete_backward_tests.rs`.
- Selection wrap (§3.3) next to the existing wrap tests in
  `src/core/commands/tests/selection_tests/delete_replace_tests.rs`.
- `"off"`: the two explicit cases of criterion 2; existing auto-pair tests
  stay green unchanged.
- `PasteFromClipboard` with clipboard text containing `"` under `"de"`.
- One regression test for criterion 7.

## Out of Scope

- Excluded contexts (190B), undo behaviour (190C), Quick Open search (190D).
- Detecting terminal paste that arrives as keystrokes.
- Single quotes and the apostrophe.
