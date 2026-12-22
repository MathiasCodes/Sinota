# 193D — Callout bar beside the bullet

Initiative: 193 · Risk: risky: changes the wrap width of callout blocks, which
renderer and command-side cursor movement must agree on, and the mouse
coordinate mapping

## Goal

A bar-style callout (`border_style = "None"`) keeps its normal bullet. The bar
moves to the right of the bullet, to the column where block text normally
starts, followed by the same gap the bullet has before the text (user
feedback from the manual test of Initiative 193).

```
• ▎ ⚠ Warnung: Dieser Vorgang kann nicht rückgängig gemacht werden
  ▎ eine zweite Zeile desselben Blocks
```

## Context

- Specs: `spec/60-content-formatting.md` §3.4B.2 (rewritten in this task's
  spec change), §3.4B.3 (frame inset, unchanged), §3.4B.6 CO-A1, CO-A2, CO-A4,
  CO-A8
- Current behaviour (193B): `apply_callout_bar` in
  `src/ui/renderer/viewport/callout.rs` replaces the bullet with `▎` padded to
  the bullet column; a collapsed callout shows the collapsed bullet in the
  callout colour.
- Wrap-width model to reuse: the frame inset of 193C
  (`CALLOUT_FRAME_INSET`, `CalloutsConfig::frame_inset`,
  `ViewportRenderer::callout_frame_inset`, `WrappedBlock::from_text_inset` in
  `src/render/wrap.rs`, the executor's `set_callouts_config` and
  `src/core/commands/helpers/wrapping.rs`). The bar segment width depends on
  `visual.standard_bullet` (its trailing whitespace), so the command side needs
  that width too, not only the callouts config.
- Code: `src/ui/renderer/viewport/callout.rs`, `viewport/block_rows.rs`,
  `viewport.rs`, `helpers/row_mapping.rs`, `page.rs`, `stream.rs`,
  `src/core/config/schema.rs`, `src/core/commands/executor/core.rs`,
  `src/app/bootstrap.rs`, `src/app/runtime/workspace_switch.rs`.

## Acceptance Criteria

1. A bar-style callout renders its bullet exactly like an ordinary block:
   standard or collapsed bullet, normal bullet colour, first visual row only;
   further rows keep the blank bullet column of an ordinary block.
2. The bar segment is `▎` (callout colour) plus the trailing whitespace of
   `visual.standard_bullet`; it stands at the ordinary text start column on
   every visual row of the block, in both focus modes (CO-A1, CO-A2, CO-A4).
   Children have no bar.
3. The callout text wraps at the wrap width minus the bar segment width.
   Up/Down cursor movement through a soft-wrapped bar-style callout moves by
   the same visual rows the renderer draws.
4. A click on the bar segment maps like a click on the first text column of
   that row; clicks on label and text map as before (CO-A8). Cursor and
   selection highlight sit on the correct columns.
5. With a non-default `standard_bullet` (for example `"-   "`), the gap after
   the bar matches that bullet's trailing whitespace.
6. Framed callouts are unchanged.
7. The parent-focus connector (`spec/40-rendering-pipeline.md` §2.2.1) is not
   drawn over the bar.
8. `./check.sh` passes.

## Tests

- Update the 193B renderer tests in
  `src/ui/tests/renderer_tests/callout_tests.rs` to the new layout; remove the
  test that expects the collapsed bullet in the callout colour and replace it
  with one that expects the normal collapsed bullet.
- Renderer tests for criteria 1, 2, 5 and a soft-wrapped callout whose wrap
  point reflects the bar segment width (criterion 3).
- A command-side test next to
  `test_move_down_in_framed_callout_wraps_with_the_frame_inset` for
  criterion 3.
- A click-mapping test on the bar segment (criterion 4).

## Out of Scope

- Frame rendering, labels, colours, configuration keys.
