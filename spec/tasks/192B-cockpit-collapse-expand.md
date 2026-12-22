# 192B — Collapse and Expand Tasks in the Cockpit

Initiative: 192 · Risk: risky (writes and removes `collapsed::` in source
blocks from a read-only virtual view; a wrong target block or transaction
could change the wrong file or break Undo/Redo)

## Goal

With a task selected in the cockpit, `Left` collapses and `Right` expands its
source block like on ordinary pages, persisted as `collapsed:: true`, so the
user can hide or reveal a task's subtree without leaving the cockpit.

## Context

- Specs: `spec/180-task-cockpit.md` §3.5 (collapse bullets), §4.4–4.6
  (mutation path, unsafe sources), TC-27;
  `spec/20-editor-interaction.md` §4.9 (semantics, TasksOverview paragraph),
  §4.10 (auto-fold unchanged); `spec/50-command-model.md` (registry,
  applicability, generated command and keymap references).
- Depends on 192A (bullet and subtree make the effect visible).
- Code:
  - `src/ui/command_registry_static.rs`: `toggle_block_collapse`,
    `collapse_block`, `expand_block` are available only in views `single` and
    `journal`; `Left`/`Right` sequences likewise. Add `tasks_overview`.
  - `src/app/main_loop_helpers.rs`: `collapsible_block` / `collapsed_block`
    capabilities come from the active or selected block; in TasksOverview they
    must come from the selected task's source block
    (`selected_tasks_overview_source`).
  - `execute_set_block_collapsed` in `src/core/commands/selection/mode.rs`:
    with no selection it falls back to `first_block_in_view()`; in
    TasksOverview no selection must be a no-op, and the target must be the
    selected, still-eligible source task. Keep the existing transaction,
    dirty marking and invalidation; add the cockpit projection refresh.
  - Generated command/keymap reference documents checked by `./check.sh`.

## Acceptance Criteria

1. In TasksOverview Select mode with a task selected whose source block has
   children, `Left` writes `collapsed:: true` and `Right` removes it, each in
   one transaction; the source page is marked dirty and shows the same state.
2. `ToggleBlockCollapse` behaves the same; all three are idempotent and no-ops
   for a task without children or without a selected task (no
   `first_block_in_view` fallback).
3. The task stays selected; the cockpit bullet and subtree update immediately;
   Undo and Redo restore the state, the projection and the selection.
4. If the selected source is missing or no longer an eligible task, nothing is
   changed (spec 180 §4.6).
5. `Left`/`Right` behaviour in SinglePage, JournalStream, backlinks and other
   virtual views is unchanged; the cockpit `d`, `p`, `g`, `c` bindings and
   dialogs keep their key ownership.
6. Command List and status hints offer the collapse commands in the cockpit
   only when the selected task can be collapsed or expanded.
7. Auto-fold on `Ctrl+T` in the cockpit is unchanged.

## Tests

- Core: collapse, expand, toggle, idempotence, leaf task, no selection,
  missing source, Undo/Redo and selection retention in
  `src/core/commands/tests/tasks_overview_tests.rs`.
- Persistence: save after a cockpit collapse writes `collapsed:: true` to the
  right block; expand removes it.
- Registry/availability: applicability and capability in TasksOverview in
  `src/app/tests/availability_predicate_tests.rs` and
  `src/app/tests/registry_consumer_tests.rs`.
- Keymap: `Left`/`Right` resolve to the collapse commands in the cockpit and
  stay unchanged elsewhere.

## Out of Scope

- Changing collapse state of descendants in the cockpit.
- Selecting child rows.
- Any rendering change beyond what 192A delivers.
