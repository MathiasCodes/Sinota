# Initiative 192 — Task Child Subtrees in the Cockpit

Version: `0.192.0-initiative` · Started: 2026-12-22 · Start commit: ffd7b34

Branch: `feature/init-192-task-child-subtrees`.

## Goal

The task cockpit shows the child blocks of every `TODO`, `DOING` and `DONE`
task below the task text, as on ordinary pages, and `Left`/`Right` collapse
and expand the selected task like everywhere else.

## Specs

- `spec/180-task-cockpit.md`: §3.4 (bullet in the Task column, child rows
  leave other columns blank, property hiding only in the task block, compact
  layout), new §3.5 (child subtrees and collapse), §4.1 (child rows skipped),
  §6 (projection refresh), TC-25–TC-28.
- `spec/20-editor-interaction.md` §4.9 (TasksOverview exception replaced) and
  §4.11.
- Relied on: `spec/20-editor-interaction.md` §4.9–4.10 (collapse semantics,
  auto-fold), `spec/16-configuration-structure.md` (`standard_bullet`,
  `collapsed_bullet`), `spec/50-command-model.md` (registry, generated
  references).

## Tasks

| Task | Risk | Status | Commit |
|---|---|---|---|
| 192A Show child subtrees in cockpit rows | normal | done | see Git log |
| 192B Collapse and expand tasks in the cockpit | risky | done | see Git log |

Status values: `open`, `in progress`, `review`, `done`.

Order: 192A → 192B (192B needs the visible subtree and bullet).

## Decisions

- 2026-12-22: Collapse state is the source `collapsed::` property, as on
  pages; `Left`/`Right` in the cockpit mutate the source block with Undo/Redo.
  No cockpit-local fold state.
- 2026-12-22: Nested tasks are not deduplicated: a child task keeps its own
  task row and also appears in its ancestor's subtree.
- 2026-12-22: Only task rows are selectable; child rows are read-only. Collapse
  state of descendants is not changeable in the cockpit.
- 2026-12-22: Compact layout shows the subtree below the detail line.
- 2026-12-22: Every table task row starts with `standard_bullet` or
  `collapsed_bullet`.
- 2026-12-22: Child property lines stay visible; only the task block's own
  valid `due::`/`priority::` (and consistent `time::`) lines are hidden.
- 2026-12-22 (Product Owner, derived): a mouse click on a child row selects
  its task, without expanding anything; a click on a task row selects it
  (clicks in the cockpit had no effect before).
- 2026-12-22 (Product Owner, 192B review): a collapse command that changes
  nothing is not a mutation on any view: it marks no page dirty and records
  no history. Side effect on ordinary pages: `Left`/`Right` with no selection
  on a leaf first block no longer selects that block.
- 2026-12-22 (Product Owner, 192B review): the inverse of an ordinary-page
  collapse transaction stays cursor-only, whatever view is active at Undo.

- 2026-12-22 (Product Owner, final review): passed. Fixed: a cockpit click
  no longer marks pages dirty; an image-only child keeps its bullet row;
  Expand is offered only for collapsed blocks with children (all views).
  Accepted: child rows show no derived duration line (spec 180 §3.5).
  Deferred to STATUS: ordinary-page click dirtiness; fold Undo restoring text.

## Open Questions

- None blocking.

## Manual Test

- Open the cockpit (`Ctrl+K t`) with tasks that have children, nested
  children, a nested `TODO` and an image embed in a child: children appear
  indented below the task text with blank Priority/Status/Due/Source cells;
  the nested `TODO` also has its own row.
- `Left` on a task with children: `▶` bullet, children hidden; the source
  page shows the block collapsed too. `Right` expands. `Ctrl+Z`/redo revert
  and restore. `Left`/`Right` on a task without children: nothing happens.
- `Up`/`Down` jump from task to task, never into child rows; a click on a
  child row selects its task.
- `Ctrl+T` DOING -> DONE with `task_status_auto_fold = true` and Show
  completed on: the task appears collapsed in Completed.
- Narrow the terminal until the compact layout appears: children follow the
  detail line.
