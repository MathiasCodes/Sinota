# Optional Task Time Tracking

Status: Delivered in version `0.184.0`.
Basis: `spec/concepts/task-time-tracking.md` and subsequent user decisions on warning placement and status cycling.

## Dependencies and scope

Read with `spec/20-editor-interaction.md` §§4.10–4.11, `spec/40-rendering-pipeline.md`, `spec/50-command-model.md`, `spec/80-journal-model.md`, `spec/95-persistence.md` §3, `spec/98-internationalization.md`, `spec/180-task-cockpit.md`, and the existing file-reload, workspace, mounted-source and two-pane contracts as applicable.

This is optional recording of elapsed wall-clock time against existing source blocks, not a claim of uninterrupted active work. Do not add a background counter, periodic document writes, sidecar database, new task syntax, or automatic tracking on an ordinary TODO → DOING status cycle. Pauses do not contribute elapsed time. The source Markdown is authoritative; totals and warnings are derived. A running interval can span application shutdown and restart.

## 1. Source format and interpretation

Each interval is an ordinary `time::` continuation/property line of its source block, not page frontmatter or hidden metadata. The existing Markdown parser, block ownership and serializer rules in `spec/95-persistence.md` §3 and §9.3–9.4 apply; repeated lines are separate intervals, not duplicate-field ambiguity. For example:

```markdown
- DOING Draft proposal
  due:: 2026-11-15
  time:: 2026-11-11T09:30:00+01:00 / 2026-11-11T10:15:00+01:00
  time:: 2026-11-11T10:45:00+01:00
```

The last interval is open. Interpret `time` keys case-insensitively; newly inserted lines use lowercase `time::`. A valid line requires a property separator of `::` followed by a space, then a strict, calendar-valid local timestamp with seconds and a numeric UTC offset: `YYYY-MM-DDTHH:MM:SS+HH:MM` or `YYYY-MM-DDTHH:MM:SS-HH:MM`. An optional end instant follows `/`. Accept extra spaces around the start, slash and end for interpretation only; new lines use one space around `/`. No offset-free or fractional-second forms are valid. Compare actual instants after applying their offsets, including across daylight-saving changes. A closed interval cannot end before its start; completed intervals cannot overlap. Zero-duration closed intervals contribute zero seconds. A tracked task may have at most one open interval. Its future-dated open start (relative to the current clock) is invalid until the clock catches up or the source is corrected. An ordinary non-task block may contain multiple start-only lines; these are notes, not running timers, and contribute no duration. If such a block later becomes a task, task validation applies before a tracking action.

Recognisable `time::`-like continuation lines with missing separator whitespace, empty or malformed values, or invalid instants are errors for the tracking interpretation, not a reason to rewrite or discard the raw source. Do not inspect fenced examples as time data. Do not change generic property parsing, metadata matching or unrelated fields to recognise them. Do not silently choose a valid subset when some time lines are invalid or ambiguous. Opening, pausing and finishing use the current local wall-clock instant with its numeric offset; shutdown and startup leave source lines untouched. Neither the displayed total nor a running clock sample is stored separately.

## 2. Source-backed actions and status

Three context-sensitive registry actions operate on the selected real source task: the selected block in Select mode, the cursor's block in Edit mode, and the selected cockpit row's original block in the Task Cockpit. They are unavailable without an eligible task. The cockpit remains a read-only projection. Recheck source ownership, task status, current text and validity at dispatch, including after reload or workspace/pane changes. No action may edit an unrelated block or choose a suspect interval to repair automatically.

| Action | Availability and effect |
|---|---|
| Start / resume | A recognised TODO, DOING or DONE task with no open interval and valid tracking data: append a line starting now (before a trailing numbering line, `spec/194-numbered-lists.md` §6) and set status to DOING. Reopening DONE retains its prior history. A DOING task without history can start its first interval. |
| Pause | A DOING task with one valid open interval: close that line at the current instant and remain DOING. A manually changed TODO/DONE with an open interval must first be repaired in source. |
| Finish tracking | A DOING task with valid tracking history: close its open interval now, if any, and set status to DONE. A paused task retains its previous end; do not fabricate an interval. |

The ordinary `Ctrl+T` cycle remains no status → TODO → DOING → DONE → no status. TODO → DOING is permitted even when `time::` data is invalid and never starts a timer. On DOING → DONE, close a valid open interval at the transition instant. If the DOING task's tracking data is invalid or ambiguous, reject this transition with source-repair feedback instead; do not hide an open interval or record a fabricated timestamp. With valid data and no open interval, only the status changes. DONE → no status preserves all time lines and any completed duration, removes the block from the cockpit, and leaves any open start as an ordinary note. Other ordinary status-cycle transitions do not automatically start or close an interval.

Direct source edits to a status keyword do not create or close intervals. A recognised task that is no longer DOING but retains an open interval shows a warning until repaired or returned to a consistent state. Removing task status entirely makes an open start an ordinary note; its missing end alone is not a warning. Other invalid lines still warn. Status auto-fold, cursor movement and cockpit selection remapping retain their existing contracts.

Each successful action and any associated status change use one source-block Command → own Transaction → normal Undo/Redo. Redo restores the original recorded timestamp instead of resampling the clock. Command-list opening, unavailable/rejected actions, drawing and clock-only refreshes change neither source nor Undo history. A time error does not disable editing an independent due date or priority; raw source editing remains available for repair.

## 3. Duration and warnings on source pages

On normal and journal source pages, show a distinct derived, read-only `Duration: …` line (German: `Dauer: …`) directly below the content of a block with a calculable duration, before its children. Indent this line and every wrapped continuation by two additional terminal cells beyond the block's tree-depth indentation; reserve that space when wrapping, including in narrow panes. Preserve the full indentation even if a very narrow pane and deep nesting leave no room to paint the derived text; do not reduce the indent to force it to fit. Retain the raw `time::` lines in both display and Edit modes; the derived line does not enter Markdown, source offsets, selectable blocks, cursor targets, Undo history or ordinary content copy/export. It remains visible while editing that block, without changing its fenced-code or child-block layout. For a recognised task, sum completed intervals and the elapsed portion of one valid open interval. For a non-task, sum completed intervals only; open starts neither tick nor contribute. With no completed interval and no running task interval, show no duration line. A valid zero-duration interval may display `0m`.

If tracking data is invalid or inconsistent, show a localised, readable `Check time entries` warning (German: `Zeitangaben prüfen`) in place of the derived duration, with the same extra indentation on the owning source block and the same extreme-width limitation. Do not display a potentially misleading partial total. Show the raw problematic lines for manual correction. A non-DOING task with an open interval also warns; an ordinary block with otherwise valid open notes does not. Distinguish this warning from independent due-date and priority warnings. Source page and cockpit both show a tracking warning for an affected task when that task is visible in the cockpit.

Display valid duration in hours and minutes: sum actual seconds first and round the positive total up once to the next whole minute (`1m` for two ten-second intervals, not `2m`). Do not show seconds, but keep them in Markdown. A task with no intervals has no duration value, not `0m`. Mark running DOING duration with `>` and paused DOING duration with `||`; a DONE task has neither marker. Running is green by default and paused subdued blue by default, both theme-configurable. The symbols carry meaning without colour. No running/paused marker applies to ordinary non-task blocks.

## 4. Cockpit layout and refresh

Add a localised Time column (`Time` / `Zeit`) between Due and Source in the existing task table. It shows the same derived task total as the source page, including a running interval. An absent interval leaves the cell empty. Invalid tracking data replaces the duration with `!` in the Time cell; the Due `!` remains in its own column and priority `?` in its own. In compact layout show the time value in the wrapped secondary detail line, or the localised `Check time entries` / `Zeitangaben prüfen` warning instead. Preserve the existing Task column's accessible text and the existing due/priority warnings. Valid interval lines may be hidden in the cockpit's Task column only; malformed, ambiguous and otherwise invalid time-like lines remain visible there for source navigation. Source pages and journals never hide raw time lines.

Fit the localised header and displayed values without imposing a limit on tracked duration. When space is insufficient for the Task column's existing minimum width, omit Source before Time, then use the existing compact layout, wrapping its details as needed; do not clip task content or a warning to make room for a time value. Existing grouping, sorting, completed visibility, source identity, selection and navigation stay unchanged.

While an open task interval is visible in a cockpit or source pane, update the displayed value as its rounded-minute result changes without requiring a keypress, writing Markdown or creating transactions. Re-evaluate the clock and numeric-offset interpretation after system clock or local time-zone changes; a future start warns instead of showing a negative value. A paused task and an ordinary open note do not tick. Repaint only affected visible state, respect inactive-pane visibility and existing responsiveness requirements; neither scan every task on each idle poll nor limit the number of accessible tasks. The engineering design of scheduling and cache invalidation belongs to implementation planning, not a new product behaviour.

## 5. Discovery, compatibility and acceptance

Expose localised, context- and state-appropriate Start/resume, Pause and Finish tracking commands through the existing registry, Command List and effective keymap. Default sequences on eligible source pages/journals and cockpit rows are `Ctrl+K z s`, `Ctrl+K z p`, `Ctrl+K z e`, respectively. Add a localised `time_tracking` namespace label for the shared prefix; preserve effective override and conflict rules of `spec/50-command-model.md` §6.3. Do not reuse the existing `Ctrl+K t` Tasks Overview leaf as a prefix, shadow editable text or consume a focused dialog's keys. Recheck applicability on command execution, not only list construction. Localised help and warning strings are UI concerns, not core data.

Acceptance must cover real source and cockpit input routes in Edit/Select modes, including an eligible and ineligible Command List; status cycling with and without valid history; pause, resume, finish and DONE reopening; elapsed time across restart and offset/DST changes; minute rounding over multiple intervals; manual status changes and repair; ordinary-block open notes; malformed, overlapping and future data; undo/redo of the exact sampled instants; save/reload and external modification; mounted and template-subtree sources; workspace and two-pane changes; narrow layout and independent field warnings. Verify the same displayed value and warning on source and cockpit, the absence of per-minute document mutations and safe stale-target rejection. Use controlled clock instants in deterministic command and rendering tests; measure the hot path on a large workspace without truncating task access.
