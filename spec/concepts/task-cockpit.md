# Task Cockpit — Product Concept

Status: Discussion concept; **not** a canonical specification or implementation authorisation.
Date: 2026-10-25
Basis: Sinota 0.179.0, existing Tasks Overview, journal, backlinks, block properties and command transactions.

## 1. User problem and objective

Tasks captured in daily journal entries lose visibility as the journal moves on. The current virtual Tasks Overview gathers open tasks by source page, but does not provide a practical due-date-driven workflow. Users currently write e.g. `Due: [[2026-10-27]]` to surface a task in the destination day's journal backlinks.

**Objective:** Evolve the existing Tasks Overview into a keyboard-first task cockpit that lets users discover, prioritise and complete tasks without moving or duplicating their original blocks. Preserve plain Markdown, local storage and outliner-style editing.

## 2. Decisions already agreed with the user

1. A task is an ordinary block whose text starts with `TODO ` or `DOING `, following the existing status detection rules; tasks without dates remain visible.
2. `DONE` tasks are excluded by default but can be shown on demand.
3. Prefer task attributes as ordinary editable block property lines, without a separate task database.
4. `due:: 2026-10-27` means due on 27 October 2026 **without** creating a journal backlink.
5. `due:: [[2026-10-27]]` means the same due date **with** an ordinary page link/backlink to that journal date.
6. When changing the date through the cockpit, preserve the existing linked/unlinked style.
7. `priority::` is part of the initial feature; `scheduled::` (date to work on a task, distinct from its deadline) is reserved as a possible later extension.
8. Editing from the cockpit must mutate the original source block through the existing command/transaction/undo path, not a virtual copy.

Example:

```markdown
- TODO Review proposal for Project Alpha
  due:: [[2026-10-27]]
  priority:: high
- DOING Prepare release notes
  due:: 2026-10-30
- TODO Clean up documentation
```

These are **block** properties (continuation lines), not page frontmatter. Avoid introducing special hidden storage for them.

## 3. Proposed first-release user experience (to confirm in canonical spec)

### Layout and default view

Build on the existing `TasksOverview` virtual target rather than add a second task system. Default grouping:

1. Overdue (due date earlier than local today)
2. Today
3. Upcoming (future due dates, ascending)
4. No due date

Within a group, propose sorting by date, then priority (high before normal before low), then stable source identity/document order. Keep `TODO` and `DOING` both visible, visibly distinguish statuses, and display task text plus source page/journal date. Avoid an excessively dense or mouse-dependent layout. Consider explicit controls for grouping by source page (existing behaviour), status, priority and date range. Preserve a discoverable keyboard command to jump to the source block.

Suggested simple display (illustrative, not binding):

```text
TASKS          Overdue 2 | Today 3 | Upcoming 5 | No date 4
OVERDUE
  TODO  Check invoice                  2026-10-23   high
TODAY
  DOING Update project status          2026-10-25   normal
UPCOMING
  TODO  Review proposal                2026-10-27   high
NO DATE
  TODO  Clean up documentation          —           normal
```

### Actions

- Retain existing `CycleTaskStatus` semantics on the source block, including selection restoration when a task disappears from a filtered view.
- Open the originating page/journal at the exact block.
- Propose a narrow due-date editor and priority editor invoked on a selected task. These edit source text via ordinary undoable commands, preserving other text and properties.
- Optional view toggles: include `DONE`, status filter, priority filter, and due-date range. Persisting filter preferences is **not** yet agreed.

## 4. Date and property semantics to specify explicitly

- Both due forms resolve to the same local calendar date. The `[[...]]` link remains literal and is indexed through the existing link/backlink system; the plain value creates no link. **Do not** synthesise backlinks from unlinked dates.
- Accept only strict valid ISO dates `YYYY-MM-DD` for the first iteration; invalid date values must not silently turn into a different deadline. Define visible feedback without hiding the task.
- Use the current local date for Overdue/Today/Upcoming boundaries; ensure an open cockpit updates when local midnight passes without requiring edits.
- Preserve linked/unlinked representation when changing dates. If no `due::` line exists, the date editor adds an unlinked `due:: YYYY-MM-DD` by default (proposal).
- Define canonical property-name matching, whitespace tolerance, duplicate `due::` and `priority::` lines, and handling of properties inside code fences before implementation.
- Define allowed priority values and default. Initial proposal: `high`, `normal`, `low`; absent means `normal`. Unknown values should remain intact in Markdown and be clearly handled in the UI.
- Preserve raw Markdown round-trip; no rewriting unrelated block text.
- Decide behaviour for a due date on `DONE` tasks and for a task with no valid due date (still listable under No date with warning).

## 5. Compatibility and architecture

- Existing status detection is at byte offset 0 (`TODO `/`DOING `/`DONE `); do not broaden it accidentally.
- The current Tasks Overview already allows `CycleTaskStatus` to mutate source blocks. Extend this source-based path rather than implement virtual mutable row storage.
- Per `spec/95-persistence.md` §3, non-metadata block properties are stored as ordinary block text; this supports `due::` and `priority::` without changing the file model.
- Per `spec/61-indexing-links-backlinks.md`, ordinary `[[Page]]` references participate in incremental backlinks indexing. Verify specifically that the linked due date on a continuation/property line is indexed after save/reload and is visible in the appropriate journal backlinks section.
- Prefer incremental task metadata indexing or bounded recomputation based on actual measured performance; honour the existing input responsiveness target.
- Source modifications must be transactional and undo/redo-compatible; derived cockpit views must update after editing, external reloads, and workspace switches.
- Respect read-only/virtual surfaces, multi-workspace boundaries, mounted directories, template-subtree exclusion, and navigation-history conventions. The exact policies need to be settled against their respective specs.

## 6. Suggested acceptance scenarios

1. Tasks in old journal pages remain discoverable in the cockpit, even without due dates.
2. An overdue task appears under Overdue; a due-today task under Today; future dates under Upcoming.
3. `due:: 2026-10-27` appears in cockpit but does not create a backlink to that date.
4. `due:: [[2026-10-27]]` appears at the same due date and creates the normal journal backlink, including after save and reload.
5. Editing the date from the cockpit preserves linked vs unlinked syntax.
6. Updating priority and cycling status update the original block; undo/redo restores both source and cockpit projection.
7. Completing a task removes it from the default open-task view; optionally showing completed tasks reveals it.
8. An undated task remains visible; malformed or duplicated properties never crash or silently lose data.
9. Navigation opens the exact source block, including journal pages and mounted sources.
10. Midnight rollover, file reload, and workspace switches refresh grouping without stale entries.
11. Clipboard/export and Markdown round-trip preserve property text and backlinks without creating duplicate task records.

## 7. Scope boundaries and unresolved decisions for Sinota-PO

This concept is deliberately not a final specification. Sinota-PO should resolve and record:

- Detailed keymap, filter controls, headings, selection and sorting rules, including whether grouping by source page remains an alternate view.
- Whether task date/priority is editable inline or via modal dialog, and how invalid input is reported.
- Duplicate/invalid property handling and exact parser grammar.
- What to do with plain non-property legacy lines like `Due: [[2026-10-27]]` (suggest: leave intact; no automatic migration; optionally document manual conversion).
- Whether `DONE` records require retention in the visible index and any large-workspace performance bounds.
- Task-subtree/template-related indexing scope and side-effects of changing properties in template definitions.
- Test coverage for the linked-property backlink across source edits, serialisation, and reload.
- Whether `scheduled::`, reminders, notification popups, recurring tasks, and advanced queries remain out of scope for this iteration (recommend yes).

## 8. Suggested hand-off

Sinota-PO should convert this concept into amendments to the canonical product specs first (particularly editor/task overview, indexing, persistence and journal backlinks where affected), then produce a bounded initiative and task breakdown, with independent review for risky persistence/navigation changes per `AGENTS.md`. Do not interpret this concept alone as authorisation to implement.
