# 194D — Toggle command

Initiative: 194 · Risk: risky: writes source text and frontmatter through a
transaction that can span several blocks

## Goal

`ToggleNumberedList` switches the numbering of the current list on and off from
the Command List, in one undoable step.

## Context

- Specs: `spec/194-numbered-lists.md` §5; `spec/50-command-model.md`;
  `spec/98-internationalization.md`; `spec/144-block-excerpt-view.md` §7
- Depends on 194B (recognition).
- Model for adding and removing a property line, including the unclosed fence:
  `edit_task_property` and `execute_task_property_edit` in
  `src/core/commands/editing/task_properties.rs`.
- Frontmatter lines are `BlockType::Property` root blocks with the complete
  line in `block.text`; the new one goes behind the last of them
  (`.agents/docs/architecture-rules.md`: frontmatter is lossless).
- Registration, following `ToggleBlockCollapse`:
  `src/core/commands/types/command.rs`, `pipeline.rs`,
  `transaction_recording.rs`, `undo.rs`, `src/ui/command_registry_static.rs`,
  `src/ui/keymap_config.rs`, `src/ui/tui/labels.rs`, `locales/en.yml`,
  `locales/de.yml`, `locales/COMMAND_MAPPING.md`,
  `src/ui/tests/fixtures/command_registry.toml`, generated `COMMANDS.md` and
  `keymap.example.toml`.

## Acceptance Criteria

1. NL-8 of `spec/194-numbered-lists.md` §7.
2. The command is listed in English and German without a default key and can be
   bound in `keymap.toml`.
3. It is unavailable or a no-op exactly where §5 says so; a no-op creates no
   transaction and does not mark a page dirty.
4. Several selected blocks with different owners change in one transaction; one
   Undo restores all of them.
5. Only the pages of changed owners become dirty.
6. In Edit mode the cursor stays at the same character of the same block.
7. Switching on and off again restores the owner's original text when it had no
   `list::` line.
8. `./check.sh` passes.

## Tests

- Command tests: child block, root block with and without existing
  frontmatter, journal day page, several owners, existing `list:: other`, two
  numbering lines, unclosed fence, empty owner text, excerpt root, frontmatter
  line, cockpit.
- Undo and Redo for a block owner and a page owner, including save and reload.
- Registry and keymap tests follow the existing fixtures.

## Out of Scope

- A default key binding; suggesting `list` in property autocomplete.
