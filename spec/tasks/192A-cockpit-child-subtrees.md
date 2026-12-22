# 192A — Show Child Subtrees in Cockpit Rows

Initiative: 192 · Risk: normal

## Goal

Every cockpit task row shows the source block's child subtree below the task
text, and table rows start with a bullet that shows the collapse state, so
the user sees a task's context without opening the source.

## Context

- Specs: `spec/180-task-cockpit.md` §3.1 (image placeholders), §3.4 (bullet,
  child rows with blank columns, property hiding only in the task block,
  compact layout), §3.5 (except the `Left`/`Right` commands, which are 192B),
  §4.1, §6, TC-25, TC-26, TC-28.
- Code:
  - `build_tasks_overview_visual_rows` in
    `src/ui/renderer/viewport/page_rows.rs`: appends task rows only; sets
    `cursor_pos` from the first row with the selected `block_id`. With nested
    tasks a child row can carry the same `block_id` before the task's own row,
    so map the cursor only to task rows.
  - `src/ui/renderer/viewport/cockpit_table.rs` (`cockpit_table_task_rows`,
    `cockpit_task_cells`, `reflow_cached_task_table_rows`) and
    `cockpit_text.rs`: Task column cell; add the bullet and the child rows.
  - `src/ui/renderer/viewport/cockpit_compact.rs`: already uses
    `standard_bullet`/`collapsed_bullet`; append the subtree after the
    detail line.
  - `render_block_with_children` in
    `src/ui/renderer/viewport/block_rendering.rs`: ordinary recursive
    rendering that respects `collapsed`; `COCKPIT_TASK_DEPTH`.
  - `src/app/runtime/render_cycle/viewport/prepared_rows.rs`: cockpit visual
    row cache and per-`block_id` duration overrides ("Only cockpit cells take
    a block-wide value"); a nested task's child row must not receive the
    Time cell value.
  - Selection paths: `src/core/commands/selection/block_navigation.rs`
    (`select_tasks_page_jump` and boundaries) and
    `execute_click_to_position` in `src/core/commands/mouse.rs` (a click on a
    child row selects its task and must not call
    `expand_collapsed_ancestors_for_block` on the child).

## Acceptance Criteria

1. Table layout: each task row's Task column starts with `standard_bullet`,
   or `collapsed_bullet` for a collapsed source block; wrapped task text
   aligns after the bullet.
2. Below the task text, the expanded source block's descendants render
   depth-first in document order, one indentation level per depth, with
   ordinary rendering and bullets, inside the Task column; Priority, Status,
   Due, Time and Source stay blank on these rows.
3. A collapsed task shows no children; a collapsed descendant shows
   `collapsed_bullet` and no descendants.
4. Child property lines (including `due::`/`priority::` of a child task) are
   visible; the task block's own valid `due::`/`priority::` lines stay hidden;
   `id::`/`collapsed::` stay hidden as usual. Image embeds in children are
   text placeholders.
5. Compact layout: the subtree follows the detail line, one level deeper than
   the task.
6. A nested task has its own task row and also appears as a child row of its
   ancestor task.
7. `Up`/`Down`, Home/End boundaries, page jumps, selection remapping, the
   selected-row highlight and back-navigation select only task rows; a click
   on a child row selects its task without expanding anything.
8. Resizing, Show completed, grouping toggle and source edits to children
   (including on ordinary pages, Undo/Redo, external reload) refresh the
   subtree without stale rows.

## Tests

- Renderer: table and compact cases (bullet, child rows with blank columns,
  collapsed task and descendant, child property lines, image placeholder,
  nested task twice) in
  `src/ui/tests/renderer_tests/task_cockpit_table_tests.rs`.
- Selection: `Up`/`Down`, boundaries and page jump over a task with a long
  subtree, cursor mapping for a nested task whose child row comes first, in
  `src/core/commands/tests/tasks_overview_tests.rs`.
- Click on a child row selects its task (mouse tests for the cockpit).
- Time cell override not applied to a nested task's child row
  (`src/app/runtime/event_loop/tests/wrapped_duration_tests.rs` or nearby).
- Refresh after a child edit on its source page, and after resize
  (`src/app/tests/task_cockpit_resize_tests.rs`).

## Out of Scope

- `Left`/`Right`/`ToggleBlockCollapse` in the cockpit (192B).
- Selecting child rows or changing descendant collapse state in the cockpit.
- Any change to ordinary page rendering.
