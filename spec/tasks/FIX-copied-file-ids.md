# FIX-copied-file-ids — Give a copied file its block IDs back

Initiative: none · Risk: risky: changes block identity in memory; a lost `id::` line breaks
references

## Goal

A file that is copied and whose original is then deleted keeps its block IDs, so references
to its blocks still work. Moving a file between two drives does exactly this.

## Context

- Specs: `spec/95-persistence.md` §10.3 (Duplicate IDs), `spec/96-file-reload.md` §3.1, §3.3
- Code: `make_cross_page_duplicates_temporary` (`src/core/persistence/duplicate_ids.rs`) and
  its callers in `load.rs`, `recovery.rs`, `src/core/reload.rs` and
  `src/core/reload/group.rs`; `handle_deleted_page_event`
  (`src/app/runtime/background_tick.rs`); `execute_confirm_delete_page`
  (`src/core/commands/lifecycle.rs`)
- Cause: the copy gets a new temporary ID while the original is loaded. Nothing records
  which ID it had, so it does not get it back when the original disappears, and the next save
  drops the `id::` line.
- Reproduced: `pages/Old.md` with a permanent ID is copied to `pages/New.md`; the watcher
  reports the new file, then the removal of the old one. After an edit, the saved `New.md`
  has no `id::` line. If the removal is reported first, the ID is kept.
- The block ID is the key in the document, the link index, the cursor, the selection, both
  panes and the history. If the page is clean and its file still holds the ID, reloading the
  page does all of this already (`reload_loaded_pages`).

## Acceptance Criteria

1. After the reproduction above, the block on `New` is permanent with its former ID, the
   saved file holds the `id::` line, and a reference on another page resolves to it.
2. The same holds if the original page is deleted in Sinota, and if it is reloaded from a
   file that no longer holds the ID.
3. It also holds if the duplicate was found at the start or a workspace switch.
4. If the copy was edited but not saved, its text and the cursor stay. If it was saved
   without the line meanwhile, the page becomes dirty and the line is written again.
5. Deleting a single block in Sinota gives no copy its ID, and Undo restores the block.
6. Of two copies, only the first in the order used on startup gets the ID.
7. A copy that received another permanent ID meanwhile, and the blocks of a conflict copy,
   stay as they are.
8. No ID is ever permanent on two blocks.
9. It also holds for duplicates found when recovered pages are loaded together
   (`reload_loadable_pages`). Two recovered pages A and B swapped files, B comes first in the
   artifact, and the copy of A cannot be written at first. Once A has been loaded from its
   file, both blocks are permanent with the IDs of their files.

## Tests

- Runtime tests with watcher events for criteria 1, 2, 4 and 6, next to
  `src/app/runtime/tests/external_takeover_tests.rs`, also with the pages in a mount.
- Tests for criteria 3, 5, 7 and 9 at the level where the behaviour is implemented.

## Out of Scope

- Duplicates within one file.
- IDs dropped by a save in an earlier session.
