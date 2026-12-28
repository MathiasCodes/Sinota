# FIX-exit-returned-id — Save an ID given back while quitting

Initiative: none · Risk: risky: writes page files at shutdown

## Goal

A block which gets its permanent ID back while Sinota quits has its `id::` line in the file,
so references to it keep working.

## Context

- Specs: `spec/95-persistence.md` §10.3, `spec/96-file-reload.md` §4.3 step 7
- Code: `process_shutdown_with_save_dirty_pages` (`src/app/runtime/shutdown.rs`),
  `resolve_conflict_headless` (`src/core/reload/conflict.rs`), `return_released_block_ids`
  (`src/core/persistence/duplicate_ids.rs`)
- Cause: the pages are saved before the conflicts are resolved. A page which gets an ID back
  through a resolution becomes dirty after that and reaches only the recovery artifact.
- Reproduced: `A.md` and `B.md` hold the same block ID, so B has a copy. B is edited and
  saved without the line. A is edited, its file is replaced by one without the ID, and
  Sinota quits. `B.md` has no `id::` line. If `B.md` is changed before the next start, a
  needless conflict copy of B appears and the ID is lost.

## Acceptance Criteria

1. In the reproduction, `B.md` holds the `id::` line after quitting and no recovery artifact
   is left.
2. If `B.md` cannot be written, or was changed outside Sinota, nothing is overwritten and the
   text of B is in the artifact or a conflict copy.
3. Pages whose external version was left alone are still not written, and each page gets at
   most one conflict copy.
4. Without a returned ID, shutdown writes no page a second time.

## Tests

- Criteria 1 to 4 through `process_shutdown`, in
  `src/app/runtime/tests/copied_file_ids_tests.rs`.

## Out of Scope

- Workspace switch, which discards the document without resolving its conflicts. It stays in
  the backlog.
