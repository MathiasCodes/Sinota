# FIX-recovery-own-save — Recognise the own save after a crash

Initiative: none · Risk: risky: changes the recovery artifact and what is recovered

## Goal

After a crash, Sinota writes no conflict copy of text which it had saved itself, and finds
the file of a page in a folder configured with `..`.

## Context

- Specs: `spec/95-persistence.md` §10.4, `spec/96-file-reload.md` §4.3
- Code: `process_persistence_tick` (`src/app/runtime/persistence_tick.rs`), `store_recovery`
  (`src/app/runtime/recovery_store.rs`), `maybe_schedule_autosave`
  (`src/app/runtime/save_pipeline.rs`), `RecoveryPageSnapshot`, `local_origin_at` and
  `recover_pages` (`src/core/persistence/recovery.rs`); the synchronous saves in
  `src/app/runtime/input_dispatch/commands.rs` and `workspace_switch.rs`
- Cause: the artifact is written at most once a second and records only the base from before
  a save. After a crash, the saved file matches neither that base nor the recorded text.
- Reproduced:
  - Edit, artifact, second edit, save, crash: the older text becomes a conflict copy.
  - Edit, autosave starts, second edit, artifact, the save completes, crash: the newer text
    becomes a conflict copy instead of being recovered into the page.
- Cause for `..`: `local_origin_at` rejects every recorded path with a parent component.
- Reproduced: `pages_directory = "../notes"` with the unsaved page `100%.md`, which
  `.gitignore` excludes before the next start. Recovery gives a conflict copy
  `100%25 (conflict …).md`. With `pages`, the text is recovered into the file.

## Acceptance Criteria

1. The first reproduction recovers without a conflict copy; the page has the saved text.
2. The second one recovers the newer text into the page, without a conflict copy.
3. A file which another program has changed is still a conflict in both cases.
4. Criteria 1 and 2 hold for autosave and for the save before a Git command and a workspace
   switch.
5. An artifact is written before a save only if it does not hold the current text already.
6. Artifacts of older versions are read as before.
7. With `..` in the configured pages or journals directory, the page is recovered into its
   file. A recorded path which leaves the configured directory in any other way is still
   rejected.

## Tests

- Criteria 1 to 5 through the persistence tick and `prepare_workspace_open`, in
  `src/app/workspace_open/tests/recovered_conflict_tests.rs`.
- Criteria 6 and 7 next to the recovery tests in `src/core/persistence/`.

## Out of Scope

- Text typed within the last second before a crash.
