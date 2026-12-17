# 190C — Undo Returns Straight Quotes

Initiative: 190 · Risk: risky (changes transaction recording and undo
coalescing; a wrong undo step can corrupt or lose text)

## Goal

Directly after a smart-quote replacement, Ctrl+Z returns the straight result,
so a straight `"` is available in prose without a detour; a second Ctrl+Z
removes it, and redo restores both steps.

## Context

- Specs: `spec/190-typographic-quotes.md` §4; `spec/30-text-buffer.md` §6;
  `spec/50-command-model.md` (InsertText coalescing)
- Code: smart-quote branch from 190A/190B in
  `src/core/commands/editing/text_ops.rs`; `record_transaction_with_delta`;
  `Transaction::can_coalesce_with` in `src/core/commands/transaction.rs`.
- Persisted mutations go through Command → Transaction (`AGENTS.md`).

## Acceptance Criteria

1. After each replacement kind (pair at opening position, closer alone,
   wrapped selection), the first undo yields the straight result of §4.7 with
   cursor and selection at the same relative position (TQ5).
2. The second undo removes the straight characters; a third undo continues
   with the text typed before the quote.
3. Redo after these undos restores the straight result, then the typographic
   result.
4. Quick typing `„Hallo` then undo removes `Hallo`, then reverts `„“` to
   `""`, then removes `""` (§4 example).
5. Skipping over a closer and all input with `"off"` or in excluded contexts
   undo exactly as before.
6. Text after undo/redo is identical to the expected text; no block,
   neighbouring text or selection is affected.

## Tests

- Undo/redo sequences for criteria 1–5 in
  `src/core/commands/tests/undo_tests.rs`, including the coalescing window
  (insert before and after the quote within `coalesce_window_ms`).

## Out of Scope

- Changing coalescing for any other input.
- A time limit for the straight-quote undo.
