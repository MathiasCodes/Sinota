# FIX-disconnected-target — Refuse targets on a disconnected drive

Initiative: none · Risk: risky: writes and removes page files; compares paths with links

## Goal

Moving a page and switching the workspace create nothing in the folder which a disconnected
drive has left behind.

## Context

- Specs: `spec/96-file-reload.md` §4.2, `spec/97-workspace-management.md` §5.4
- Code: `is_folder_of_disconnected_mount` and `execute_confirm_move_page_to_workspace`
  (`src/core/commands/lifecycle.rs`), `CommandFailureReason`
  (`src/core/commands/types/result.rs`), the move dialog in
  `src/app/runtime/input_dispatch/dialogs.rs` (`mark_move_failed`),
  `process_pending_workspace_switch` (`src/app/runtime/workspace_switch.rs`)
- Cause: the move compares the target only with the folder of the mount itself, as typed or
  canonical. A missing folder has no canonical path, so a link above it is not resolved. The
  switch checks nothing.
- Reproduced, each with a disconnected mount:
  - Moving a page to `<mount>/sub` succeeds and creates `sub` in the folder left behind.
  - Moving a page to `<link>/drive`, where `drive` is missing, creates `drive`.
  - Switching to the folder of the mount creates `.sinota`, `journals` and `pages` there.

## Acceptance Criteria

1. One function decides for a path whether it lies in the folder, or below it, of a
   disconnected mount or of the disconnected workspace. For a path which does not exist, its
   nearest existing parent folder is resolved and the rest is appended.
2. The three reproductions fail. No folder is created, the page and its file are unchanged,
   and the present workspace stays open.
3. The switch checks this together with the format marker, before anything is saved or
   written. The error is shown in the dialog.
4. Switching to the disconnected workspace itself, or to a folder in it, fails too, also if
   no page is unsaved.
5. Both dialogs name the disconnected folder, in English and German.
6. Moving into and switching to a connected mount, a folder below it, an empty new mount or
   any other folder works as before.

## Tests

- Move: beside `test_move_into_a_disconnected_mount_fails` in
  `src/core/commands/tests/lifecycle_tests.rs`; the case with a link for Unix only.
- Switch: `src/app/runtime/workspace_switch/tests/`.

## Out of Scope

- A known workspace which is not loaded (`FIX-ask-missing-workspace`).
- The mounts of a disconnected workspace, whose `mounts.toml` cannot be read then.
