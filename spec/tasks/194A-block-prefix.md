# 194A — One source for the block prefix

Initiative: 194 · Risk: risky: touches drawing, cursor and mouse coordinate
mapping of every block view

## Goal

The prefix text of a visual row (today the standard or collapsed bullet) and
its width are decided in one place and carried by the row. Every consumer reads
them from there, so that 194B can replace the bullet by a number without
touching each view. Nothing changes visibly.

## Context

- Specs: `spec/40-rendering-pipeline.md` §4.8, §17;
  `spec/194-numbered-lists.md` §4.1 (what follows in 194B)
- Today about 20 places choose between `standard_bullet` and
  `collapsed_bullet` from `row.collapsed` or `block.collapsed`:
  - drawing: `src/ui/renderer/viewport.rs`, `page.rs`, `stream.rs`
    (`calculate_indent_and_bullet`)
  - row building: `src/ui/renderer/viewport/page_rows.rs`, `stream_rows.rs`,
    `cockpit_children.rs`, `cockpit_compact.rs`
  - mapping: `src/ui/renderer/helpers/code_block.rs`
    (`calculate_cursor_x_position`), `helpers/row_mapping.rs`
    (`row_char_offset`)
  - inline images: `src/ui/inline_images.rs`
- `VisualRowKind::DerivedDuration` rows and `derived_duration_rows`
  (`viewport/block_rows.rs`) use a fixed prefix width of 2.
- `VisualRow` is defined in `src/ui/renderer/types.rs`.

## Acceptance Criteria

1. Outside tests, configuration and callout gap calculation
   (`callout_bar_gap`), exactly one function chooses between
   `standard_bullet` and `collapsed_bullet`.
2. Drawing, cursor position, mouse mapping and inline image position of a row
   use the prefix carried by that row.
3. Duration rows use the width of the block's prefix instead of the constant 2;
   with the default bullets their position is unchanged.
4. Rendering, cursor and click behaviour are otherwise unchanged; existing
   renderer tests, including `row_builder_characterisation`, pass without
   changed expectations.
5. `./check.sh` passes.

## Tests

- A test with bullets of different widths (for example `"- "` and `">>> "`)
  that checks drawing, cursor column and click mapping of a collapsed and an
  expanded block.
- A duration row under a bullet wider than two cells.

## Out of Scope

- Numbers, `list::` recognition, wrap width changes.
- The wrap width ignores the block's depth today; leave that as it is.
