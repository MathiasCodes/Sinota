# Task Time Tracking — Product Concept

Status: Discussion draft; **not** a canonical specification, implementation plan or authorisation to implement.
Date: 2026-11-11
Basis: User discussion about optional task time tracking; current task and Markdown contracts in `spec/20-editor-interaction.md` §4.10–4.11, `spec/180-task-cockpit.md` and `spec/95-persistence.md` §3.

## 1. Objective and meaning

Let a user optionally record time intervals against an existing TODO/DOING/DONE source block and see their summed duration in the Task Cockpit and on the source page. Ordinary non-task content blocks on journal and normal pages may also contain `time::` lines and show the duration of their completed intervals. This is elapsed time between explicit start and stop instants, **not** a claim that the user was actively working for every minute. Pauses exclude their elapsed time. A running task interval counts time while Sinota is closed. No background counter writes or separate task database are needed.

The existing task-status cycle (`Ctrl+T`: no status → TODO → DOING → DONE → no status) remains available. An ordinary TODO → DOING cycle does not start tracking. This concept does not activate a second initiative while Public Alpha Readiness is in progress.

## 2. Agreed user actions and status transitions

Three context-dependent actions apply to the selected source task: in Select mode the selected block, in Edit mode the block containing the cursor, and in the Task Cockpit the selected row's original source block. They are unavailable without an eligible task. The cockpit is a read-only projection, not a second writable task.

| Action | Availability and effect |
|---|---|
| Start / resume | When no interval is open, create one with the current start instant and set the task to DOING. This also permits reopening DONE and appending to its existing history. For an already DOING task with no history, this begins its first interval. |
| Pause | Only while an interval is open: set its end instant, retain DOING. A later start/resume opens a new interval. |
| Finish tracking | Only on a DOING task with tracking history: if an interval is open, close it; if paused, keep its already recorded end. Set the task to DONE. No fabricated interval is added to a paused task. |

An ordinary `Ctrl+T` DOING → DONE transition also closes an open interval at that transition. With no open interval it changes only status. A normal DONE → no-status transition preserves all `time::` source lines; the block ceases to be a task and disappears from the cockpit, without implicit deletion of its history. A later task status can make that history visible again.

Directly editing the task's status keyword in Markdown does **not** create or close an interval. If it leaves an open interval on a still-recognised task that is no longer DOING, show a tracking warning without rewriting the source. If it instead removes task status altogether, a remaining open `time::` line becomes a permissible start-only note on an ordinary block: no warning merely for lacking an end. This distinction avoids time records arising from transient typing while preserving meeting notes that leave the cockpit intentionally.

All three actions, and the status changes they perform, use the normal source-block Command → Transaction → Undo/Redo path. Redo restores the original recorded instants; it does not sample the clock again. Opening a command list, rejecting a command and rendering the cockpit do not change document or Undo state.

## 3. Source representation

Every interval is a separate ordinary continuation/property line of its source Markdown task block, not page frontmatter or hidden block metadata. Local wall-clock timestamps include their numeric UTC offset and seconds. Illustrative agreed syntax (the dates are examples, not data to generate):

```markdown
- DOING Draft proposal
  due:: 2026-11-15
  time:: 2026-11-11T09:30:00+01:00 / 2026-11-11T10:15:00+01:00
  time:: 2026-11-11T10:45:00+01:00
```

The last line is open. Pause or finish adds its end instant on that same line. Repeated `time::` lines are intentional intervals, **not** ambiguous duplicates like repeated `due::` or `priority::` lines. The source is the sole authority; the sum is derived, not stored separately. Ordinary Markdown persistence rules still govern continuation lines, including code fences. All `time::` lines remain visible on ordinary source pages and journals even when the block is not being edited; the cockpit shows a summary instead of copying valid interval lines into its Task column. In Edit mode the raw lines remain directly editable for correction.

Recognise `time::` without regard to key case, but write new lines with lowercase `time::`. Require an actual property separator (`::` followed by a space) and a strict timestamp `YYYY-MM-DDTHH:MM:SS+HH:MM` or `YYYY-MM-DDTHH:MM:SS-HH:MM`: calendar-valid date, seconds and numeric UTC offset are required; fractional seconds and offset-free forms are not accepted. Interpret extra spaces around the start, `/` and end without normalising unrelated source text; newly written lines use one space at each separator. Compare instants with their offsets accounted for, including across daylight-saving transitions. An end before its start or overlapping completed intervals is invalid. On a tracked task, at most one interval may be open. On an ordinary non-task block, multiple start-only `time::` lines are allowed and are not, by themselves, invalid. They contribute no elapsed duration. If that block later becomes a task, task validation applies before a tracking action.

Neither clean shutdown nor next startup modifies intervals or their state. In particular, if a line was open, time with the application closed contributes to its eventual or currently displayed duration. A paused interval remains closed across restarts.

## 4. Cockpit presentation

Add a Time column to the normal task table, showing the sum of completed intervals plus the elapsed part of any open interval, in hours and minutes (for example `1h 25m` or `27h 10m`). Sum actual seconds first, then round the total **up** to a whole minute: a positive total below one minute shows `1m`, while two ten-second intervals still show `1m`, not `2m`. Keep seconds in storage but do not display them here. A task with no intervals has an empty cell, **not** `0m`. On narrowing the cockpit, drop Source before Time; at still narrower widths, the compact view includes the time value in its detail line rather than squeezing the Task column.

On both journal and normal source pages, render a distinct read-only `Duration: …` line directly below the content of any block with a calculable duration. This line is never stored as Markdown or selectable as a separate block; the raw `time::` lines remain visible and editable, including while editing the same block. For a recognised task, use the same completed-plus-running total as in the cockpit and update it while the interval is open. For an ordinary non-task block, sum **completed intervals only**; an open start-only line is a note, does not tick or cause a warning, and with no completed interval there is no duration line. A completed task that becomes an ordinary block retains its recorded completed intervals and derived duration on the source page, but is absent from the cockpit.

Mark a running DOING task with `>` and a paused DOING task with `||` next to its duration. A completed task shows its duration without either symbol. Defaults: green for running and subdued blue for paused, theme-configurable; symbols remain legible and meaningful without colour. Existing status, priority, due-date, source, group and completed-visibility rules remain unless a later canonical spec explicitly changes them.

While the cockpit or source page displays an open task interval, update its visible elapsed duration without requiring user input, when the rounded minute value changes. This only rereads the clock and redraws; it does not write a per-minute value to Markdown or create Undo transactions. The exact repaint scheduling and efficient invalidation still need engineering design.

## 5. Safety and availability

Invalid, ambiguous or inconsistent tracking data (for example a malformed instant, an end before its start, overlapping completed intervals, or two open intervals on a task) remain untouched in the source. Keep the block accessible and show a visible warning instead of a potentially misleading duration in the cockpit and/or on its source page. Reject **tracking** actions for an affected task until the user repairs its `time::` lines manually. A future-dated open task start relative to the current clock likewise yields a warning instead of a negative duration and blocks tracking actions until the clock catches up or the source is corrected; an ordinary local daylight-saving change is not a clock error. Do not auto-pick a valid subset or silently repair source text. On a non-task block, one or more open starts are *not* errors, but malformed values and overlapping completed intervals still warrant a warning instead of a total. Other task fields are independent: a tracking error is not, by itself, a reason to disable due-date or priority editing.

At dispatch, validate the current source block and eligible status again, including for cockpit rows, external reload and workspace changes. Never write to a stale or unrelated block. If a DOING task's tracking data is invalid or ambiguous, reject the ordinary `Ctrl+T` transition to DONE with source-repair feedback as well as the tracking commands; do not silently hide an open interval or fabricate a timestamp. Other status transitions and the exact warning affordance require reconciliation with the canonical editor rules.

## 6. Discoverability and shortcuts

Expose the three localised commands in the existing command registry and Command List only when their context and state permit them. Use the same configurable default shortcuts on source pages/journals and in the cockpit:

| Shortcut | Action |
|---|---|
| `Ctrl+K z s` | Start / resume |
| `Ctrl+K z p` | Pause |
| `Ctrl+K z e` | Finish tracking |

The `z` prefix means time (German *Zeit*). Resolve effective-keymap conflicts and pending-sequence labels through the existing registry/namespace rules; the current `Ctrl+K t` Tasks Overview command cannot be used as a prefix. Do not shadow text entry or a focused dialogue. The proposed sequences are not a substitute for checking the eventual registry and user overrides during implementation.

## 7. Open specification details before implementation

- Specify detection of malformed `time::`-like lines and fenced examples without changing unrelated property parsing; reconcile the strict timestamp format with platform clock input and preservation of pre-existing raw whitespace.
- Specify the Time column's width, header, wrapping/compact fallbacks and warning marker in both supported locales; check that existing priority/due warnings remain distinct and task text remains accessible at narrow widths. Specify read-only source-duration placement without changing cursor/source coordinates or child-block hierarchy.
- Design efficient refresh scheduling at rounded-minute changes, including clock corrections and time-zone/DST changes, without repainting the entire workspace unnecessarily or limiting task counts.
- Reconcile remaining status transitions and direct source edits on invalid tracking data with a visible warning and safe repair route, including when the block ceases to be a task.
- Validate interactions with Undo/Redo, save/reload, external modification, mounts, template-subtree exclusions, workspace switching, two-pane ownership, completed-row selection and command-list availability.
- Confirm theme defaults and overrides, localised help/labels, standard keymap collisions and tests through actual source and cockpit input routes.

These details are not implementation permission. Before planning, reconcile this draft with canonical specs and the active workstream, then request approval for the resulting scope.
