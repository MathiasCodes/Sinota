# FIX-rejected-file-warning — Report a rejected file once

Initiative: none · Risk: normal

## Goal

A file which is rejected because its page name or an alias is taken is reported once, and
again when there is something new to say.

## Context

- Specs: `spec/96-file-reload.md` §4.1 (last paragraph), §3.3
- Code: `queue_files_no_longer_ignored`, `route_event_to_import_path`,
  `handle_reload_failure`, `handle_deleted_page_event`
  (`src/app/runtime/background_tick.rs`); `duplicate_paths`, `rejected_takeovers`
  (`src/app/runtime/state.rs`)
- Cause of the repetition: after a change of `.gitignore`, only `duplicate_paths` is known
  as rejected. It holds one path per page and no file rejected because of an alias.
- Reproduced: a new file with the alias of another page is reported, and again after each of
  two unrelated changes of `.gitignore`.
- Cause of the missing warning: `rejected_takeovers` keeps the entry of a file which is not
  loaded, because `handle_deleted_page_event` removes it only with a loaded page. The next
  retry of the parked event clears it.
- Reproduced: a new file which takes a block ID from a page and has the alias of another one
  is rejected, deleted and created again within the retry interval. No warning is shown.
  After the interval, it is shown.

## Acceptance Criteria

1. In the first reproduction, the changes of `.gitignore` give no further warning, also for a
   second duplicate of a page and for the changed file of a loaded page.
2. In the second one, the warning is shown again, however fast the file is created again.
3. A rejected file whose content or cause has changed is reported again.
4. A rejected file is loaded as soon as the cause is gone and an event or a retry looks at it,
   as before.
5. A file rejected because of an alias, under the name of a new page which was never saved and
   has no text, is reported once and not at every retry of the conflict (every two seconds).
6. What is remembered about a file is dropped once it is loaded or gone, and on a workspace
   switch.

## Tests

- Criteria 1 and 3 in `src/app/runtime/tests/changed_gitignore_tests.rs`, next to
  `known_duplicates_are_not_reported_again`.
- Criterion 2 in `src/app/runtime/tests/external_takeover_wait_tests.rs`.
- Criterion 5 in `src/app/runtime/tests/unloadable_conflict_tests.rs`.

## Out of Scope

- Errors of pages with unsaved text (`src/app/runtime/conflict_report.rs`), which are already
  shown once.
