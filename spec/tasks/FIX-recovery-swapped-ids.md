# FIX-recovery-swapped-ids — Keep block IDs when recovered pages swapped files

Initiative: none · Risk: risky: crash recovery; a lost `id::` line breaks references

## Goal

If files took block IDs from each other while Sinota was not running after a crash, every
block keeps its permanent ID, also if several of the pages are recovered.

## Context

- Specs: `spec/96-file-reload.md` §3.3 (last item) and §4.3, `spec/95-persistence.md` §10.3
- Code: `resolve_recovered_conflicts` (`src/app/workspace_open/mod.rs`),
  `resolve_conflict_noted` and `resolve_conflict_headless` (`src/core/reload/conflict.rs`),
  `reload_pages` (`src/core/reload/group.rs`)
- Cause: every conflict is resolved on its own. When the first page is loaded from its new
  file, the other recovered page still holds the ID, so the block becomes a temporary copy
  (`repair_duplicates`). `reload_pages` can already replace several pages together.
- Reproduced: pages A and B, each with one permanent ID and unsaved text in the recovery
  artifact; the files swap their names; the workspace is opened with
  `prepare_workspace_open`. The block on A has a temporary ID. With unsaved text in A only,
  both IDs are kept.
- `resolve_conflict_headless` is also used at shutdown, where the document is not saved
  afterwards. That path loses no ID.

## Acceptance Criteria

1. After the reproduction above, both blocks are permanent with the IDs of their files, and
   the text of both recovered pages is in one conflict copy each.
2. The same holds for a rotation of three files, and for a chain in which A was renamed to B
   and B to C, whatever the order of the pages in the artifact. In the chain, page A is gone.
3. If the copy of one page cannot be written, that page stays recovered and dirty and the
   others are still resolved.
4. If the file of one page is rejected or cannot be read, the others are still loaded, and
   that page stays dirty with its copy, as before.
5. The warnings name the same pages and copies as before, one for each page.

## Tests

- Swap, rotation and chain, with all pages recovered and in both orders, through
  `prepare_workspace_open`, in `src/app/workspace_open/tests/`.
- One page whose copy cannot be written and one whose file is rejected because of an alias.

## Out of Scope

- The runtime reload after watcher events, which already replaces such pages together.
- Conflict copies that are not needed (backlog).
