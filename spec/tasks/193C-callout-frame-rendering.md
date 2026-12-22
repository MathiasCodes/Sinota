# 193C — Callout frame rendering

Initiative: 193 · Risk: risky: adds synthetic header/footer rows and frame
geometry that affect viewport clipping and coordinate mapping

## Goal

With `border_style = "Single"`, `"Double"` or `"Rounded"` for a kind, callouts
of that kind render inside a frame like a bordered code block, with symbol and
label in the top border.

## Context

- Specs: `spec/60-content-formatting.md` §3.4B.3, §3.4B.4, §3.4.4 (bordered
  code blocks: synthetic rows, viewport clipping, blank rows)
- Depends on 193A and 193B.
- Code: bordered code-block rendering in `src/ui/renderer/code_block.rs`,
  `src/ui/renderer/helpers/code_block.rs`, `src/ui/renderer/page.rs`,
  `src/ui/renderer/stream.rs` (border chars, header/footer rows, inner
  padding); callout row building from 193B

## Acceptance Criteria

1. A framed callout renders a header row with symbol and label in the top
   border, content rows inside left and right borders, and a footer row, using
   the glyphs of the configured `BorderStyle` and the callout colour (CO-A6).
2. Non-focused: marker hidden, no inline label in content rows. Focused: frame
   stays, content rows show the raw text including the marker.
3. The block bullet appears on the header row; the bullet column shows no bar.
4. Viewport clipping of header or footer still renders full frame geometry on
   visible content rows; no extra blank row is introduced and a following
   empty block keeps its own row (same rules as §3.4.4).
5. Cursor, selection and mouse mapping stay correct in both focus modes.
6. Works in the views listed in §3.4B.4.
7. `./check.sh` passes.

## Tests

- Renderer tests for each border style, both focus modes, a wrapped framed
  callout, header/footer clipped at the viewport edge, and a framed callout
  followed by an empty block.
- Mapping test for a click inside a framed callout.

## Out of Scope

- Background fill for callouts.
- Any change to code-block frames.
