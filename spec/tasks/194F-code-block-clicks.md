# 194F — Clicks on displayed code blocks

Initiative: 194 · Risk: risky: changes the wrap cache key that rendering and
mouse mapping share

## Goal

A click on a non-focused block with a code snippet places the cursor at the
clicked character. Today the click does nothing.

## Context

- Specs: `spec/40-rendering-pipeline.md` §17; `spec/194-numbered-lists.md`
  §4.2 and NL-5 (clicks match the rendered rows of an item)
- Found in the 194B review by reading the code; not reproduced yet. The defect
  is older than Initiative 194.
- Cause according to the review: `get_or_wrap_block`
  (`src/ui/renderer/viewport.rs`) passes the width reduced by the code block
  decoration to `WrappedBlock::from_text_inset`, which stores it as the cache
  width. `wrapped_block_for_click` (`src/app/runtime/runner.rs`) looks up the
  full width and misses. The renderer's own lookup misses for the same reason,
  so these blocks are rewrapped on every full build.
- `WrappedBlock` stores its `inset` since 194B, and cached rows are reused only
  when it matches. The decoration width can become part of the inset; it must
  then be known before the cache lookup.

## Acceptance Criteria

1. In Edit mode, a click on a code row of a non-focused block places the cursor
   at the clicked character (`spec/20-editor-interaction.md` AC-M1; in Select
   mode a click only selects, AC-M2), with and without border and line numbers, also in a numbered item
   and on a soft-wrapped code line.
2. Clicks on the border, line numbers and text outside the snippet follow
   `spec/40-rendering-pipeline.md` §17.
3. The renderer reuses its cached rows for an unchanged code block and never
   reuses rows wrapped for another decoration width.
4. Rendering is otherwise unchanged. In particular, a block with a block
   reference is rewrapped when the referenced text changes.
5. `./check.sh` passes.

## Tests

- A regression test through `dispatch_primary_click` that fails without the
  fix; variants for the cases of criterion 1.
- A cache test: an unchanged code block is a cache hit; a change of the wrap
  width by exactly the decoration width does not reuse old rows.

## Out of Scope

- The hidden numbering line (194C).
- Clicks behind a block reference `((id))`: they map to an offset in the
  resolved text instead of the stored text in every kind of block. Older
  defect, noted in `STATUS.md` as a separate bugfix.
- Appearance of code blocks.
