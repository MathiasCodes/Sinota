# FIX-own-save-event — Judge a changed file only after the running save

Initiative: none · Risk: risky: decides between reloading a file and writing a conflict copy

## Goal

A page's own autosave never gives a conflict copy, and a change made outside Sinota right
after an autosave is loaded instead of being dropped.

## Context

- Specs: `spec/96-file-reload.md` §4.3 (paragraph on a running save), §3.3
- Code: `handle_modified_page_event` and `matches_pending_local_save`
  (`src/app/runtime/background_tick.rs`), `prepare_autosave_request`
  (`src/app/runtime/save_pipeline.rs`), `must_wait` (`src/app/runtime/page_takeover.rs`)
- Cause: while a save is pending, the page still has the base from before it. The handler
  reads the file several times and compares it with that old base, while the save worker
  can replace the file between two reads.
- Reproduced, dropped change: `- text` is edited and autosaved as `- edited text`. Before
  the completion is applied, the file gets its former text `- text` again and the event is
  handled. The page then stays on `edited text`, clean, and no further event comes.
- Reproduced, needless copy: the same with `- outside`. The page loads `outside`, but
  `edited text`, which was saved and not edited since, is also written as a conflict copy.
- Not reproduced, as it depends on timing: the file is replaced by the save worker between
  two reads, and the own save is taken for an external change.

## Acceptance Criteria

1. After the first reproduction and the completion of the save, the page shows `text`.
2. After the second one, the page shows `outside` and there is no conflict copy.
3. If the page was edited after the save was prepared, the second one gives exactly one
   conflict copy, with the newer text.
4. An event for a file which holds what the running save writes is dropped as before.
5. An event which waits for a save is handled after the completion, also if the save failed
   or met a conflict, and no new autosave of that page starts before. Continuous editing
   does not defer it without end.
6. Events for other pages are not held back.

## Tests

- Criteria 1 to 6 through `process_background_tick` and the autosave pipeline, in
  `src/app/runtime/tests/save_pipeline_tests.rs` or a new file next to it.

## Out of Scope

- Deletion events, which already wait for a pending save.
