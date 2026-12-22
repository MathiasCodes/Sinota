# 191B — Typographic Single Quotes

Initiative: 191 · Risk: risky (two-step undo through the transaction history,
as in 190C; a wrong grouping can lose or corrupt typed text on undo/redo)

## Goal

With `editor.smart_quotes = "de"` or `"en"`, typing `'` in the block editor
produces typographic single quotation marks and the apostrophe by spec 190,
with the same excluded contexts and two-step undo as `"`.

## Context

- Specs: `spec/190-typographic-quotes.md` §2 (style table), §3.1 (opening
  position, now after an opener of either kind), §§3.2–3.5, §4, §5, TQ1–TQ9.
- Depends on 191A (straight `'` behaviour, used in excluded contexts and as
  the first undo state).
- Code:
  - `SmartQuotes` in `src/core/config/schema.rs`: `pair()` gives the double
    characters; add the single opener, single closer and apostrophe.
  - `src/core/commands/editing/text_ops.rs`: the `text == "\""` branch in
    `execute_insert_text`, `execute_smart_quote_insert` (straight `"`
    hard-coded in the selection wrap, the skip check, `execute_auto_pair_insert`
    and `insert_text_at_cursor`), `replace_straight_quotes`,
    `is_quote_opening_position`, and `auto_pair_matching_closer` for
    Backspace.
  - `src/core/commands/editing/quote_context.rs`
    (`cursor_in_quote_excluded_context`) applies unchanged to `'`.
- §3.1 changes for `"` too: after the single opener (`‚` or `‘`) `"` now
  opens a pair.

## Acceptance Criteria

1. With `"de"`, every `'` example in spec 190 §3.2 holds; with `"en"`, the
   same with `‘` and `’`, including `‘Hallo|` giving `‘Hallo’|` (TQ2).
2. With `"de"`, `'` after a letter inserts `’`, or `‘` when the logical line
   before the cursor has more `‚` than `‘`; with `"en"` it inserts `’` (TQ9).
3. `'` after the double opener opens a single pair (`„|“` gives `„‚|‘“`); `"`
   after a single opener opens a double pair.
4. With a selection, `'` wraps it in the single opener and closer and keeps
   the selection (TQ3).
5. Backspace between an adjacent single opener and closer deletes both; with
   `"off"` it deletes one character (TQ1, TQ4).
6. The first undo after a pair, an apostrophe, a lone closer or a selection
   wrap yields the straight result (`''`, `'`, `'selection'`); the second
   removes it; redo restores both steps; neither coalesces with neighbouring
   typing (TQ5).
7. In each excluded context of spec 190 §5, `'` behaves as 191A (TQ6).
8. Application paste of text containing `'` is unchanged; `'` in Quick Open
   or a dialog stays straight with `"de"` (TQ7, TQ8).
9. All existing `"` tests stay green.

## Tests

- Editing: each `'` row of spec 190 §3.2 for `"de"` and `"en"`, §3.5 with and
  without an open single quotation, nesting both ways, Backspace, in
  `src/core/commands/tests/editing_tests/insert_and_delete_backward_tests.rs`.
- Excluded contexts: one `'` case per context next to the existing `"` ones.
- Selection wrap in `src/core/commands/tests/selection_tests/delete_replace_tests.rs`.
- Undo/redo for pair, apostrophe, lone closer and wrap in
  `src/core/commands/tests/undo_tests.rs`.
- Paste: extend `paste_from_clipboard_keeps_straight_quotes_with_smart_quotes`
  with `'`.

## Out of Scope

- Distinguishing apostrophes at an opening position or before a single closer
  (spec 190 §1 Non-Goals).
- Highlight boundaries (191C).
