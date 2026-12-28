# FIX-copy-if-loadable — Write one conflict copy, once the file can be loaded

Initiative: none · Risk: risky: decides where unsaved text is kept

## Goal

A changed file which cannot be loaded gives no conflict copy for every edit and no alert
every two seconds. The unsaved text stays in the page until the conflict can be resolved.

## Context

- Specs: `spec/96-file-reload.md` §4.3 steps 2 to 7, §3.3, §4.1; `spec/95-persistence.md`
  §10.4
- Code: `handle_modified_page_event`, `handle_reload_failure`
  (`src/app/runtime/background_tick.rs`), `prepare_takeover`
  (`src/app/runtime/page_takeover.rs`), `write_copy_or_block`,
  `report_reload_failed_after_copy`, `follow_renamed_page`, `show_resolved_conflicts`
  (`src/app/runtime/conflict_resolution.rs`), `stage_page` and `validate_aliases`
  (`src/core/reload/group.rs`), `resolve_conflicts_together`
  (`src/core/reload/conflict.rs`)
- Cause: the copies are written before the file is loaded and validated. A retry reuses a
  copy only while the local text is unchanged and the copy has the same path.
- Reproduced, for a file with an alias of another page and for invalid UTF-8:
  - Three edits, each followed by a retry, give four conflict copies.
  - The error returns at every retry after it was dismissed. The error of a copy which
    cannot be written (read-only folder) does so too.
  - If the copy is renamed in Sinota, the next retry writes another one.

## Acceptance Criteria

1. While the file cannot be loaded, no copy is written, however often the page is edited and
   the resolution retried. The page stays dirty and editable, its file is not written, and the
   recovery artifact holds its text.
2. The same applies to all pages which would be replaced together with a rejected file, and
   to a recovered page at workspace open.
3. Once the file can be loaded, exactly one copy holds the latest text, the page shows the
   file, and the warning names both.
4. The error names the page and the cause. It is shown once per page and cause, also for a
   copy which cannot be written, and again if the cause changes or after the conflict was
   resolved. It counts as shown only once a frame has drawn it.
5. Quitting and switching the workspace write one copy also if the file cannot be loaded.
   After an aborted switch, that copy is reused while text and file are unchanged, also if it
   was renamed in Sinota. If it was deleted, a new one is written.
6. An external deletion gives a copy as before.

## Tests

- Criteria 1 to 4 through `process_background_tick`, with an alias of another page and with
  invalid UTF-8, next to the tests of save conflicts in
  `src/app/runtime/tests/save_pipeline_tests.rs`. The test
  `failing_reload_after_copy_writes_one_copy_blocks_the_page_and_skips_recovery` asserts the
  former behaviour and has to follow the spec.
- Criterion 2 for a group in `external_takeover_wait_tests.rs`, for recovery in
  `src/app/workspace_open/tests/recovered_conflict_tests.rs`.
- Criterion 5 for shutdown and for an aborted switch.

## Out of Scope

- Warnings for rejected files of clean or not loaded pages (`FIX-rejected-file-warning`).
- Notices replaced by other alerts (`FIX-lost-notice`).
