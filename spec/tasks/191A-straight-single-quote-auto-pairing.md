# 191A — Straight `'` Auto-Pairing

Initiative: 191 · Risk: normal (ordinary text insertion through the existing
command path; no persistence or platform-specific code)

## Goal

Typing `'` in the block editor auto-pairs at an opening position, skips over a
straight `'` closer, wraps a character selection, and Backspace deletes an
adjacent `''` pair, while apostrophes inside words stay single. This is the
straight behaviour that `smart_quotes = "off"` and the excluded contexts of
spec 190 §5 rely on.

## Context

- Specs: `spec/20-editor-interaction.md` §4.4 (auto-pairing special case),
  §4.7 (the `'` opening-position rule), §11.1 (selection replace exception);
  `spec/190-typographic-quotes.md` TQ1, TQ6.
- Code: `src/core/commands/editing/text_ops.rs`: `execute_insert_text`
  (selection-wrap branch via `selection_wrap_chars`, skip-over branch via
  `auto_pair_closer_char`, auto-pair branch via `auto_pair_chars` and
  `execute_auto_pair_insert`), `execute_delete_backward` via
  `auto_pair_matching_closer`, and `is_quote_opening_position`.
- Until 191B, the smart-quote branch handles only `"`; `'` must take the
  straight path in every `smart_quotes` style for now.

## Acceptance Criteria

1. Without a selection, `'` at the block start, at a logical-line start, or
   directly after whitespace, `(`, `[` or `{` inserts `''` with the cursor
   between them.
2. Without a selection, `'` after any other character inserts a single `'`
   (`don|` gives `don'|`; `&|` gives `&'|`), unless criterion 3 applies.
3. With the cursor directly before a straight `'`, typing `'` moves the cursor
   over it and inserts nothing, at any position.
4. With a character selection, `'` wraps it in `'…'` and keeps the selection,
   as `"` does.
5. Backspace with the cursor between an adjacent `''` deletes both.
6. All existing auto-pairing behaviour of `(`, `[`, `{`, `"` and `` ` `` is
   unchanged.

## Tests

- In `src/core/commands/tests/editing_tests/insert_and_delete_backward_tests.rs`
  next to the existing auto-pair tests: pairing at each opening position,
  single `'` inside a word and after punctuation, skip-over, Backspace pair
  deletion, and an undo of a paired insert removing both characters in one
  step.
- In `src/core/commands/tests/selection_tests/delete_replace_tests.rs`:
  selection wrap with `'` keeps the selection.

## Out of Scope

- Typographic single quotes and the apostrophe (191B).
- Highlight boundaries (191C).
