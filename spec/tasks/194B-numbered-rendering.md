# 194B — Numbered rendering

Initiative: 194 · Risk: risky: wrap width now depends on siblings and parent,
and renderer and command-side cursor movement must agree on it

## Goal

Items of a list whose owner carries `list:: numbered` show aligned numbers
instead of bullets in every view that renders document blocks.

## Context

- Specs: `spec/194-numbered-lists.md` §2, §3, §4.1, §4.2, §4.4;
  `spec/95-persistence.md` §3.1, §5.2
- Depends on 194A.
- Recognition belongs in `src/core/format/`; `task_metadata.rs`
  (`parse_task_metadata`) is the model for property lines outside fences. It
  must report which line is effective, because 194C to 194E need it.
- Page owner: frontmatter lines are `BlockType::Property` blocks at the start
  of `page.root_blocks`.
- Wrap width: callouts already wrap narrower through
  `WrappedBlock::from_text_inset` (`src/render/wrap.rs`),
  `callout_text_inset` (`src/ui/renderer/viewport/callout.rs`) and, on the
  command side, `src/core/commands/helpers/wrapping.rs` with
  `set_callouts_config` (called from `src/app/bootstrap.rs` and
  `src/app/runtime/workspace_switch.rs`). Both insets add up for a callout that
  is a list item.
- **Cache trap:** `WrapCacheKey` contains the block's own revision and width,
  not the inset. An item's inset changes when siblings or the owner change,
  while its own revision stays the same. Both the renderer cache and the
  executor cache must not return rows wrapped for another inset. Check
  the prepared rows (`src/app/runtime/render_cycle/viewport/prepared_rows.rs`)
  and block-level invalidations for the same problem.
- Cockpit: child rows build their prefix in
  `src/ui/renderer/viewport/cockpit_children.rs`; task rows keep bullets.
  Since 194A both get it from `block_prefix` / `block_prefix_of`
  (`viewport/block_rows.rs`), so the callers must be separated:
  `cockpit_column_prefix` (used for both), `cockpit_compact_prefix_width` and
  `render_single_block` for cockpit task rows.

## Acceptance Criteria

1. NL-1, NL-2, NL-3, NL-4, NL-5, NL-10 and the "no effect" part of NL-7 of
   `spec/194-numbered-lists.md` §7.
2. Children of numbered items keep the ordinary indentation.
3. Editing the owner's text so that the line appears or disappears updates all
   items on the next render.
4. Numbering a page with n root blocks costs O(n) per render pass, not O(n²).
5. Pages without numbered lists render and wrap as before.
6. Saving and reloading a numbered list preserves the text verbatim (NL-11).
7. `./check.sh` passes.

## Tests

- Recognition: case variants, last line decides, other values, first line,
  fenced line, frontmatter.
- Renderer: 9, 10 and 100 items; a collapsed item; nested numbered and bulleted
  lists; heading, task, code block and both callout styles as items.
- Wrapping: a soft-wrapped item before and after the list grows from 9 to 10
  items, with a warm cache, in the renderer and through a vertical cursor
  movement command.
- Click mapping on a numbered, wrapped item with wide characters.
- One test each for Journal Stream, backlinks, block excerpt root and cockpit
  child rows.
- From the 194A review: a prefix that is not two cells wide in the Journal
  Stream (duration row, cursor, click) and for the position of an inline image.
- A native v1 fixture page with a numbered list in
  `tests/fixtures/markdown-v1/`, listed in its README and asserted by
  `tests/markdown_v1_fixtures.rs`.

## Out of Scope

- Hiding the property line (194C), the command (194D), Enter and merging (194E).
