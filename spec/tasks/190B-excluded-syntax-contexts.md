# 190B — Excluded Syntax Contexts

Initiative: 190 · Risk: normal (decides only which character is inserted;
no persistence or platform-specific code)

## Goal

Where `"` is syntax, typing it keeps the straight character even when
`editor.smart_quotes` is active, so code, queries, properties and links stay
valid.

## Context

- Specs: `spec/190-typographic-quotes.md` §5; `spec/60-content-formatting.md`
  §3.4, §3.6, §4.2, §4.4.2a, §4.4.3, §4.4.4; `spec/95-persistence.md` §3.1,
  §5.3
- Code: the smart-quote branch added by 190A in
  `src/core/commands/editing/text_ops.rs`. Existing parsers in
  `src/core/format/` and `src/core/code_block.rs` may be reused if they give
  the definitions of §5 for the text before the cursor; §5 is authoritative
  where they differ (for example unclosed `{{`, `[[` or fences while typing).

## Acceptance Criteria

1. In each context of spec 190 §5, `"` produces exactly the result of
   `spec/20-editor-interaction.md` §4.7 (pair, skip or wrap) (TQ6).
2. Unclosed constructs count as in §5: an open fence to the block end, `{{` or
   `[[` without a closer on the same logical line, a block starting with
   `{{query` without `}}`.
3. Directly outside each context the replacement applies again, for example
   after the closing backtick, after `]]`, and in the label `[…]` of a
   Markdown link.
4. Headings, quote blocks and task blocks are not excluded.

## Tests

- One test per context row of §5, including the unclosed variants, and one
  test per boundary of criterion 3, next to the 190A tests.

## Out of Scope

- Undo behaviour (190C).
- Changing the parsers' own recognition rules for rendering.
