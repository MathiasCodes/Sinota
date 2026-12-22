# Task Cockpit (Initiative 180)

Status: Canonical product specification for delivered behaviour.
Date: 2026-12-22
Basis: Approved task cockpit decisions, 25–26 October 2026; table row layout and No date ordering, 30 October 2026 (§3.1, §3.4); child subtrees and collapse, 22 December 2026 (§3.5).
The optional Time column and status changes referenced below are future target
behaviour under `spec/184-task-time-tracking.md`, not part of the delivered cockpit.

## Dependencies and scope

Read with `spec/10-core-architecture.md`, `16-configuration-structure.md`, `20-editor-interaction.md`, `30-text-buffer.md`, `40-rendering-pipeline.md`, `50-command-model.md`, `60-content-formatting.md`, `61-indexing-links-backlinks.md`, `67-navigation-history.md`, `75-backlinks-ui.md`, `80-journal-model.md`, `95-persistence.md`, `96-file-reload.md`, `97-workspace-management.md`, `147-mountable-markdown-directories.md`, `165-split-view-reference-pane.md`, `179-block-templates.md`, and `.agents/docs/architecture-rules.md` as applicable to each task.

Extend the **existing** virtual `TasksOverview` target into a keyboard-first task cockpit; do not introduce a separate task system or persistent task database. Tasks stay ordinary source blocks in Markdown. Derived rows must not become writable document blocks or create page files. Keep the existing `[tasks]` enable/disable and virtual-page title behaviour (`spec/15-configuration.md`).

### Out of scope for the first release

No `scheduled::`, reminders, notifications, recurrence, advanced queries, date-range/status/priority filters, automatic legacy-property migration, new task storage, or persistence of grouping/filter preferences across application sessions. Do not change generic task-prefix recognition, template semantics, or unrelated query/property-browser functionality.

## 1. Task identity and inclusion

1. Existing `spec/60-content-formatting.md` §4.5 recognition is authoritative: the block text must start at byte offset zero with precisely `TODO `, `DOING `, or `DONE `; no alternative task or checkbox syntax is added.
2. The default cockpit includes `TODO` and `DOING` blocks, whether dated or undated. `DONE` blocks are excluded by default and included only when **Show completed** is enabled.
3. Preserve the established Tasks Overview source scope, including normal pages, journal pages, mounted Markdown sources, and existing exclusions. Specifically, exclude blocks belonging to template subtrees per `spec/179-block-templates.md` §5. Do not fabricate additional source blocks.
4. Every task row retains the real source page identity and source block identity. Direct edits target that original block; no copy or materialised virtual task is stored.
5. Existing `CycleTaskStatus` semantics and the task-status auto-fold option remain unchanged for tasks without tracking data; optional tracking adds the DOING -> DONE rules in `spec/184-task-time-tracking.md` §2. Recompute the projection after a status change, preserving selection as far as possible under existing remapping and navigation-history rules.

## 2. Block properties and dates

### 2.1 Storage and recognition

- `due::` and `priority::` are **ordinary non-metadata block-text continuation lines**, not frontmatter or separate fields. The existing `spec/95-persistence.md` §3.1 property-line grammar and §3.2/§9.3 lossless-text rules govern storage.
- Recognise such properties only outside fenced code snippets; text inside fences stays literal block content. Do not change the general link parser or reinterpret unrelated raw Markdown.
- Task metadata is a **derived interpretation** of block text, not an additional persisted source of truth.
- For **task due/priority properties only**, compare property keys case-insensitively: `due::`, `Due::` and `DUE::` refer to the same field, likewise `priority::`. The underlying property-line grammar remains `spec/95-persistence.md` §3.1: after `::`, either a space followed by the value or the end of the line; leading/trailing line whitespace is allowed, and value whitespace is trimmed **for interpretation only**. These task-specific rules do **not** change the exact lowercase-only matching of metadata keys `id::` and `collapsed::`.
- Recognise at most one property line of each key for an unambiguous value. **All duplicates**, including two identical values or keys differing only in case, are ambiguous. They produce warnings, contribute no effective value, and are never automatically merged, removed or chosen by order.
- A task-specific key-like line with missing separator whitespace, such as `due::2026-10-27` or `priority::high`, is not a valid property under §3.1; preserve it as text, show a task-metadata syntax warning and do not evaluate it. Code-fenced text is not inspected as task metadata or warned about.
- The source text is the sole authority. For one valid, unambiguous property, a dialog can replace its value while retaining the line's key spelling and indentation. A missing property is added with a lowercase key. Invalid or ambiguous metadata of **the field being edited** must first be repaired manually in the source block; dialogs must not select or rewrite suspect lines.

### 2.2 Due date

The supported v1 representations are:

```markdown
- TODO Review proposal
  due:: 2026-10-27
- TODO Submit expenses
  due:: [[2026-10-27]]
```

- Both resolve to the same **local calendar date**, 27 October 2026. Only a strict, calendar-valid ISO value `YYYY-MM-DD` is a supported due date in v1; malformed and impossible dates are not repaired or reinterpreted.
- The plain representation **does not** create a journal link or backlink. The linked representation contains an ordinary `[[...]]` page link; the existing link/backlink engine handles it and canonicalises journal identity to `YYYY_MM_DD` according to `spec/80-journal-model.md` §3.3. Do not synthesise backlinks for plain dates.
- Editing an existing valid due date via the cockpit must preserve the linked versus plain representation. When a due date is added to a task that has none, use the **plain** representation. The editor permits removing a due date, removing only the corresponding property line while retaining unrelated source text. Edits are blocked for the affected field if its property is invalid or ambiguous, as specified in §5.
- `Due: [[2026-10-27]]` and similar legacy prose are not `due::` properties: leave them unchanged, do not interpret them as cockpit deadlines and do not migrate them automatically. Any literal link in this prose still participates in the **existing** backlink system.
- A task without a valid, unambiguous due date is not hidden: place it under **No date** with a visible warning when a malformed or duplicate due property exists. An absent property is an ordinary undated task, without a warning.
- A malformed or duplicate `due::` prevents **due-date dialog changes** until the source text is repaired. The priority dialog remains available if the priority property itself is valid or absent.

### 2.3 Priority

- Initial supported priority values: `high`, `normal`, `low`. An **absent** `priority::` property means `normal`.
- The property is editable in ordinary Markdown and via a cockpit dialog. Changing it must preserve unrelated text and properties.
- Priority values are **case-sensitive** and must be precisely `high`, `normal` or `low` after trimming surrounding value whitespace. For example `priority:: HIGH` is invalid; do not silently normalise it.
- Unknown, malformed or duplicate priority values stay in the source unchanged, display a warning, and have **no effective priority**. For sorting, put tasks with invalid or ambiguous priorities **after tasks with valid priorities**, including absent priority (which means `normal`), within the same date group. Preserve stable source order among such invalid-priority tasks. Editing that field from the cockpit is disabled pending manual source repair; the due-date dialog may still be used if its own field is valid or absent.

## 3. Views, grouping and sorting

### 3.1 Default date-oriented view

On opening the cockpit, show the following groups in order:

1. **Overdue:** valid due date earlier than the current local calendar day.
2. **Today:** due date is the current local day.
3. **Upcoming:** valid due date later than the current local day.
4. **No date:** no valid, unambiguous due date; invalid/ambiguous due data stays visible here with a warning.
5. **Completed:** visible only when **Show completed** is on; contains `DONE` tasks, regardless of their due date, in **both** grouping modes.

Empty groups may be omitted. Each task row shows priority, status, task text, due date and source page/journal context, with optional time, in the table layout of §3.4. Group headers remain at the left margin; task rows start one visual indentation level inside their group. The indentation is presentation-only: task rows must not inherit source indentation or change stored Markdown, source identity, selection or navigation. Headers, the column header and spacing rows remain non-selectable. Apply the same layout to date, source-page and Completed groups.

Markdown image embeds in cockpit task rows and their child rows (§3.5) are text-only placeholders (their
alt text); the cockpit does not reserve blank image rows or emit image-protocol
draw commands, even when the active terminal supports inline images. Opening
the source block retains its ordinary page/journal image behaviour.

Preserve deterministic ordering: within date-bearing open groups, order by due date ascending, then effective priority (`high` before `normal` before `low`, with invalid/ambiguous priority last), then stable source page and document order. For the No date group, sort by effective priority, then put journal sources before normal pages: journal sources by journal date **descending** (newest day first), normal pages in stable source page order; within one source keep document order. Keep **Completed** in stable source page and document order; do not invent a completion timestamp. Warnings do not change the relative ordering among rows otherwise equal under these rules.

### 3.2 Alternative source-page view

Retain the established grouping **by source page** for open `TODO` and `DOING` tasks, with source-document depth-first order within each page. Make the date-oriented and source-page grouping modes switchable from the cockpit. When **Show completed** is on in source-page mode, list `DONE` tasks in **one separate global Completed group at the end**, with each row identifying its source page; do not interleave completed rows with open tasks under source-page headers. No third grouping mode is added.

### 3.3 Controls and lifetime

The **only** first-release filtering control is Show/Hide `DONE`. The only grouping control switches between date-oriented and source-page grouping. Do **not** implement additional status, priority, or date-range filters.

Remember these choices during the current application session, including leaving the cockpit and returning through normal navigation where feasible. Do not persist them to `config.toml`, workspace UI state, or other files; a fresh application session starts from date grouping with completed hidden. The precise view-state restoration mechanism must respect existing navigation history and the two-pane runtime.

### 3.4 Table row layout

Task rows use fixed columns, in this order:

| Column | Width | Content |
|---|---|---|
| Priority | 1 cell | `↑` high, empty for normal (explicit or absent), `↓` low, `?` for an invalid or ambiguous priority |
| Status | longest status keyword (`DOING`) | `TODO`, `DOING` or `DONE`, styled as today |
| Task | remaining width | Bullet, then task text without the leading status keyword, then the child subtree (§3.5) |
| Due | 10 cells | Valid due date as `YYYY-MM-DD`; empty when absent; `!` when the due property is invalid or ambiguous |
| Time | fits the localised header and visible duration | Optional summed elapsed time; empty when absent; `!` on invalid tracking data (`spec/184-task-time-tracking.md` §4) |
| Source | longest visible source label, at most 24 cells | Source page or journal display name, dimmed; longer labels are clipped with `…` |

- Status, Due, Time and Source are at least as wide as their localised column header labels, so header labels are never clipped. If a time value cannot fit without reducing Task below its minimum, use the compact layout rather than clipping task text or imposing a duration limit.
- Columns are separated by at least one space. Measure every symbol and label with the existing terminal-safe display width; do not use emoji.
- Priority is never conveyed by colour alone. A distinct style for `↑`, `↓` and the warning markers `?` and `!` is allowed.
- The Task column starts with the configured bullet: `collapsed_bullet` when the task's source block is collapsed, otherwise `standard_bullet` (`spec/16-configuration-structure.md`), as on ordinary pages. Task rows show this bullet even when the source block is an item of a numbered list; child rows (§3.5) show numbers (`spec/194-numbered-lists.md` §4.4).
- Only the first visual row of a task carries priority, status, due, time and source. Task text wraps inside the Task column; continuation rows leave the other columns blank, so wrapped text aligns with the task text after the bullet. Child rows (§3.5) also leave the other columns blank.
- The Task column renders the source block through the ordinary block renderer (inline formatting, links, image placeholders per §3.1). In the task block itself, it hides `due::` and `priority::` lines that are the **valid, unambiguous** effective value of their field, and may hide valid, consistent `time::` interval lines represented in the Time column. Invalid, malformed and duplicate due/priority lines, invalid or inconsistent time-like lines, and all other property lines stay visible, so the problem remains findable next to its field marker. An effective `list:: numbered` line is hidden as on ordinary pages (`spec/194-numbered-lists.md` §4.3). Hiding is presentation-only; stored Markdown is unchanged.
- The `?` and `!` markers replace the separate warning detail line. No secondary detail line is shown in table layout.
- One non-selectable, localised column header line (Status, Task, Due, Time, Source; the Priority column header is empty) appears once at the top of the cockpit, below the page header and above the first group. An empty cockpit shows no column header.
- The Source column is shown in both grouping modes.
- Narrow viewports: when the Task column would be narrower than 20 cells, omit the Source column and its header label before Time. When it is still narrower than 20 cells, fall back to the previous compact layout: task text **including its status keyword** one indentation level inside the group (valid property lines stay hidden), followed by a wrapped secondary detail line (due date, priority, time, source) and any warning, without column header. A tracking error is labelled `Check time entries` / `Zeitangaben prüfen` in this detail line, not merely `!`. The child subtree (§3.5) follows below the detail line, one level deeper than the task.

### 3.5 Child subtrees and collapse

- Every task row shows the source block's descendants below the task text, as on ordinary pages: depth-first in document order, each child one visual indentation level deeper than its parent, through the ordinary block renderer with its own bullets. Child rows are presentation-only and do not change stored Markdown, source identity or projection order.
- Child blocks render exactly as on ordinary pages, including their property lines. The §3.4 hiding of valid `due::`, `priority::` and `time::` lines applies only to the task block itself, not to children; metadata properties such as `id::` and `collapsed::` stay hidden as usual. Child rows show raw `time::` lines but no derived duration line; a nested task's time appears in its own task row.
- Collapse state comes from the source: when the task block carries `collapsed:: true`, its children are hidden and its bullet is `collapsed_bullet`. A collapsed descendant is shown with `collapsed_bullet` and without its own descendants.
- A nested task keeps its own task row under §1–§3 **and** appears as an ordinary child row inside its ancestor task's subtree. It is not deduplicated, and either occurrence may be in a different group.
- Only task rows are selectable. Child rows are never selected; `Up`/`Down` skip them like headers and spacing, and `Enter`, `Ctrl+T`, `d`, `p` and tracking commands continue to act on the selected task. A mouse click on a child row selects the task whose subtree contains it; it neither selects the child nor expands anything.
- With a task selected, `Left` (`CollapseBlock`), `Right` (`ExpandBlock`) and `ToggleBlockCollapse` apply to the task's source block with the semantics of `spec/20-editor-interaction.md` §4.9: only when the block has children, idempotent, persisted by writing or removing `collapsed:: true` in the source block. Each change is one source mutation through the ordinary Command -> Transaction -> Undo/Redo path (§4.4–4.6); the task stays selected and the projection refreshes. Without a selected task, or for a task without children, the commands are no-ops.
- Collapse state of descendants cannot be changed in the cockpit; the user opens the source to do so.
- `editor.task_status_auto_fold` keeps its existing effect on the source block (`spec/20-editor-interaction.md` §4.10); the cockpit shows the resulting state.

## 4. Interaction and mutations

1. Open the existing Tasks Overview command/virtual target; it remains a Select-only, read-only presentation surface. Maintain existing source navigation: `Enter` on a selected row opens its original source block in Edit mode, normal pages in SinglePage and journal sources in JournalStream at the correct day. `Up` on the first selected task and `Down` on the last selected task leave that task selected; neither clears selection nor wraps to the opposite end. Movement between groups still skips non-selectable headers, spacing and child rows (§3.5). With no task selected, retain the existing Select-mode convention: `Down` selects the first task and `Up` selects the last; an empty cockpit remains without selection.
2. `CycleTaskStatus` continues to operate on the original source block, not virtual text. The result and Undo/Redo update the visible projection; when a row disappears after a change, remap selection according to the existing nearest-selectable-row contract.
3. Provide compact **keyboard-driven dialogs** for editing the selected task's due date and priority, and discoverable commands to open them. They must not require a mouse. Use existing dialog and command availability conventions. The command IDs, default cockpit-only keybindings, modal input ownership and dialogue behaviour in §8 are normative. An affected field with an invalid, malformed or duplicate property must be shown with a warning and **cannot be edited through its cockpit dialog**; the dialog must not auto-repair it or attempt to choose a line. Source navigation remains available for manual repair.
4. Opening or cancelling a dialog does not mutate data. A confirmed valid edit changes only the appropriate source-block property text, using a dedicated core mutation Command -> one own Transaction -> normal Undo/Redo path and the shared runtime execution boundary (`spec/50-command-model.md` §2.2, §4.2–4.3).
5. A mutation must preserve every unrelated text line and property, update block revision, dirty state, link index, derived cockpit projection and affected render state, and remain safe on save, reload, Undo and Redo. No mutating command may delegate transaction ownership to another mutating `execute_*` method.
6. When a source has disappeared, is no longer an eligible task, or otherwise cannot be edited safely, do not modify a different block by accident. Provide the established contextual rejection/feedback without silently changing data.
7. Preserve virtual/read-only-surface restrictions, pane ownership and navigation history. Do not treat a displayed task row as a second writable source.

## 5. Invalid and duplicate metadata

The user-approved rule is: **warn; do not evaluate invalid or ambiguous fields**.

- Keep every affected task listed, preserving all source Markdown exactly until the user explicitly edits it; no automatic repair, duplicate winner selection or silent value normalisation.
- Treat **any** second occurrence of the same task property as ambiguous, even when the two parsed values agree. Keys differing only in case count as duplicates. This affects only the duplicated field.
- Warn about malformed values (invalid calendar date, unknown priority, empty value), multiple lines for one key and recognisable missing-space forms (`due::2026-10-27`, `priority::high`) outside code fences. Do not interpret them as a valid effective field.
- An invalid or ambiguous `due::` means **No date**, with warning. A missing `due::` means No date without warning.
- An invalid or ambiguous `priority::` contributes no effective priority and sorts after valid priorities within its date group, with warning. A missing `priority::` means normal priority without warning.
- Show an unobtrusive but discoverable warning marker or message associated with the task; the user must be able to find the problematic field via source navigation. Do not turn the task into an unselectable row.
- The due or priority dialog must **not** edit an invalid or ambiguous occurrence of the **same** field. The user repairs it in the source block first. A problem in one field does not block edits of the other valid or missing field.
- Only task-property interpretation gets case-insensitive key matching. Metadata properties (`id::`, `collapsed::`), arbitrary other property keys, and all existing persistence rules remain unchanged.

## 6. Reactivity, correctness and compatibility

- Use the user's local date/time-zone semantics already established by `spec/80-journal-model.md`; date grouping must refresh when local midnight passes without needing a source edit. Date/time must not undermine deterministic headless command tests: derived projection should receive a controlled reference date for tests.
- Keep the projection current after task-text edits, due/priority changes, status cycling, collapse/expand and child-block edits (including on ordinary pages), Undo/Redo, structural changes, template-subtree membership changes, source removal, external file reload, and workspace switches. Respect external-reload dirty-page conflict policy in `spec/96-file-reload.md`.
- Continue honouring mounted content roots and workspace isolation (`spec/147-mountable-markdown-directories.md`, `97-workspace-management.md`); do not materialise virtual pages or missing journal pages merely to display task metadata.
- Link occurrences on `due:: [[YYYY-MM-DD]]` are ordinary page links. Validate index updates and backlinks before/after save, reload and Undo/Redo. Links in template subtrees remain excluded from reverse-index sources per existing rules.
- The headless editor core owns interpretation and commands; the TUI owns display and dialogs. Maintain existing centralised HashMap Document structure and no new sidecar task storage.
- Keep input responsiveness requirements (`spec/10-core-architecture.md`: target <16 ms; hard limit <50 ms) for navigation and repainting after the cockpit is built. A one-time delay for the initial full projection and visual-row build on opening a large cockpit is acceptable; measure and disclose it rather than claiming it meets the hot-path budget. Subsequent paints and keypresses must not rescan the workspace. Use measured incremental caching or bounded recomputation if necessary, without changing task semantics or limiting the accessible tasks.
- Respect internationalisation and terminal keymap/command registry conventions; UI labels, warnings and dialogs require supported locale texts.

## 7. Acceptance scenarios

- **TC-01** Historical TODO/DOING blocks from journals, normal pages and mounts appear even without `due::`; template-subtree tasks do not.
- **TC-02** Strict valid due dates are classified into Overdue, Today, Upcoming against a deterministic injected local day, including leap-day and year-boundary cases.
- **TC-03** `due:: 2026-10-27` creates no journal backlink; `due:: [[2026-10-27]]` creates the ordinary backlink to the canonical journal key, including after save/reload.
- **TC-04** Editing due dates preserves linked/plain syntax, adds plain text by default and can remove a due line; unrelated text remains byte-for-byte unchanged where existing persistence rules allow.
- **TC-05** `priority:: high|normal|low` is interpreted and displayed; missing priority defaults to normal. Mixed-case key names are recognised, but mixed-case priority **values** are invalid. Whitespace is trimmed for interpretation without rewriting raw text.
- **TC-06** The default cockpit has date groups; users can switch to source-page grouping preserving source order. When completed tasks are shown, the separate Completed group remains at the end in both modes.
- **TC-07** Only Show completed is a filtering control; `DONE` is absent by default and appears in Completed when enabled. No extra filters or saved filter preferences appear.
- **TC-08** Status changes mutate source, refresh results and selection, and remain Undo/Redo-compatible.
- **TC-09** Compact dialogs can update due/priority via dedicated transactions; cancelling makes no change, confirming updates source and projection, Undo/Redo is symmetric.
- **TC-10** Invalid/multiple metadata never crashes, hides a task, changes its raw Markdown automatically or silently evaluates ambiguous values. Identical duplicates are ambiguous, and missing-space property-like lines are warned about. Invalid due places the task under No date; invalid priority sorts after valid priorities. The affected field's dialog refuses editing until source repair while the other valid field remains editable.
- **TC-11** `Enter` opens the exact source block, including journal day and mounted sources; back-navigation restores the cockpit and a sensible selected row.
- **TC-12** External reload, structural/source removal and workspace switching do not leave ghost rows or stale data.
- **TC-13** Midnight rollover regroups an unchanged open cockpit without a document mutation or synthetic journal creation.
- **TC-14** Property lines remain round-trip-safe through save, reload, clipboard/export and Undo/Redo; no duplicate task records are materialised.
- **TC-15** Performance measured for large synthetic workspaces meets existing input responsiveness guardrails for navigation and repainting after the initial build; a measured one-time cold opening delay is acceptable. Rendering unchanged state does not repeatedly parse every task.
- **TC-16** Default grouping and completed-toggle settings reset on process restart; there is no new persisted UI preference.
- **TC-17** The context-specific `d`, `p`, `g` and `c` bindings work only in the active cockpit Select view, do not shadow ordinary text entry, and are configurable through the canonical command registry.
- **TC-18** The due-date dialogue confirms only valid ISO dates or an explicitly selected Remove action; `Tab`/`Shift+Tab` change its focus, `Esc` cancels without mutation, and unavailable or ambiguous metadata cannot be overwritten.
- **TC-19** The priority dialogue offers only high/normal/low, supports arrow selection, confirms with `Enter`, cancels with `Esc`, and does not persist an unchanged default-value selection.
- **TC-20** `Up`/`Down` over selected cockpit tasks move in the current projection order and stop at the first/last selectable task without clearing selection or jumping across the list. Group headers and spacing are skipped; both grouping modes and the separate Completed group obey the same boundary rule. No-selected and empty-list behaviour is unchanged.
- **TC-21** Task rows show the §3.4 columns: `↑`/empty/`↓`/`?` priority, status, task text, ISO due date or `!`, optional time value or `!`, and source; wrapped task text stays inside the Task column; one column header appears above the first group and none in an empty cockpit.
- **TC-22** Valid, unambiguous `due::` and `priority::` lines are hidden in the Task column; consistent valid `time::` lines may also be hidden there. Invalid, malformed, duplicate due/priority, inconsistent time-like and unrelated property lines remain visible; stored Markdown, selection and source navigation are unaffected.
- **TC-23** No date orders by effective priority, then journal sources newest day first, then normal pages in stable order, with document order within one source.
- **TC-24** Narrowing the viewport first drops the Source column, then falls back to the compact two-line layout, without clipping task text or warnings; keep Time until the compact fallback and show its value or labelled warning in the detail line.
- **TC-25** Every task row shows its child subtree in document order with ordinary rendering and bullets: in the Task column of the table layout, with the other columns blank, and below the detail line in the compact layout. Child property lines stay visible; only the task block's own valid `due::`/`priority::` lines are hidden.
- **TC-26** Table task rows start with `standard_bullet`, or `collapsed_bullet` for a collapsed source block; a collapsed task shows no children, and a collapsed descendant shows no descendants.
- **TC-27** `Left`/`Right` on a selected task with children write/remove `collapsed:: true` in the source block through one transaction each; Undo/Redo restore the state and the projection; the task stays selected. Leaf tasks and no selection are no-ops. The ordinary page shows the same collapse state.
- **TC-28** A nested task appears both as its own task row and as a child row of its ancestor task. Child rows are never selectable: `Up`/`Down` skip them, a click on one selects its task, and boundary, remapping and back-navigation rules are unchanged.

## 8. Keyboard controls and compact dialogues

### 8.1 Context-scoped default keymap

The existing `TasksOverview` view and command `open_tasks_overview` retain
`Ctrl+K t`. `cycle_task_status` remains `Ctrl+T`, and `Enter` on a task
row remains `open_task_source_from_selection`. Standard Select-mode
navigation, normal history navigation and `Esc` behaviour remain unchanged.

Add the following **configurable registry commands** with effective applicability
`view:tasks_overview, mode:select, surface:ordinary`, only when the active
input owner is the cockpit rather than a focused dialogue or other overlay:

| Default key | Stable command ID | Behaviour |
|---|---|---|
| `d` | `open_task_due_dialog` | Open due-date editor for the selected task |
| `p` | `open_task_priority_dialog` | Open priority selector for the selected task |
| `g` | `toggle_task_grouping` | Toggle Date / Source pages grouping |
| `c` | `toggle_task_completed` | Toggle the separate Completed group |

The `d` and `p` commands require a selected, still-eligible source task.
`g` and `c` work even when no task row is selected. They only change
session UI state; they do not mutate Markdown or enter Undo history.
All four keybindings are local to TasksOverview: in ordinary page Edit mode,
the same letters remain text input. They must not interfere with the existing
`Ctrl+K g` Git namespace or with keys owned by a modal dialogue. Respect
the command-centric overrides, normalisation, generated command/keymap
references and registry collision checks of `spec/50-command-model.md`.
These letters were checked against the pre-initiative generated standard
keymap; the implementation must verify effective-context conflicts again.

Provide discoverable hints in the cockpit status bar/help without hard-coded
strings; all user-facing text is localised per `spec/98-internationalization.md`.

### 8.2 Due-date dialogue (`d`)

Show a compact, centred, keyboard-only modal headed **Edit due date** and
identify the selected task by a short, clipped source-task label.

- The date input uses `YYYY-MM-DD`. Prefill it from an unambiguous valid
  source `due::`; otherwise start empty with a format hint.
- Initial focus is on the date input. Validate strictly against calendar
  dates as the user types; show concise feedback for an invalid entry.
  `Enter` on the date input confirms **only** a valid date. An empty
  input does not implicitly remove an existing due date.
- Present a distinct **Remove due date** action in the same dialogue.
  `Tab` moves between date input and Remove action; `Shift+Tab` returns.
  `Enter` on the Remove action removes the property line. Disable the action
  when there is no due property. `Esc` cancels from either focus target.
- A valid confirmed date retains the source line's linked versus plain style.
  Adding a previously absent date uses plain `due:: YYYY-MM-DD`.
  The dialogue does **not** offer a control that changes link style.
  Display a quiet informational hint when preserving an existing linked
  representation, without changing that representation.
- If the source due property is invalid, syntactically malformed, duplicated
  or otherwise ambiguous, do **not** open an editable date dialogue.
  Show an existing-style contextual warning directing the user to the source
  block. The other field can still be edited when valid.
- Confirmation dispatches one dedicated source mutation command (e.g.
  `SetTaskDue` with an optional date), whose own transaction handles
  the write, invalidation and Undo/Redo. Cancellation and failed validation
  dispatch no mutation.

### 8.3 Priority dialogue (`p`)

Show a smaller, centred **Edit priority** modal identifying the selected
source task and offering a single keyboard selection:

- `high`, `normal`, `low`, in that order.
- Preselect the existing valid value or `normal` for an absent property.
- `Up`/`Down` change the highlight; `Enter` confirms; `Esc` cancels.
  No mouse is required and changing the highlighted choice does not mutate
  the document.
- Confirmation dispatches a dedicated transactional source mutation command
  (e.g. `SetTaskPriority`). Selecting an unchanged value is a no-op;
  in particular, confirming `normal` on a task without a priority line
  does not create a redundant `priority:: normal` line.
- If `priority::` is invalid or ambiguous, refuse opening an editable
  dialogue, show a source-repair warning, and leave the due dialogue usable
  when its own field is valid or absent.

### 8.4 Focus, failure and safety

While a task dialogue has focus, its keys have priority over cockpit
shortcuts and ordinary edit commands. `Esc` cancels and restores the
previous cockpit selection without changing source or undo history.
A successful confirmed change closes the dialogue, refreshes the virtual
projection and keeps the same task selected where possible; otherwise use
the existing nearest-selectable-row remapping rule.

Before committing a dialogue result, verify that the source task still
exists and the relevant original property is unchanged since dialogue
opening. If it has changed (including an external reload), reject the stale
edit without overwriting Markdown and show clear feedback. Follow
`spec/50-command-model.md` §2.2 and §§4.2–4.3 for transaction ownership
and shared execution boundaries. No dialogue may directly edit a virtual
task row, update a linked date via an unlinked rewrite, or auto-repair
malformed properties.
