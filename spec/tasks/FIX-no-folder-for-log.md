# FIX-no-folder-for-log — Create no folder for the log and the UI state

Initiative: none · Risk: normal: concerns no page text

## Goal

While a drive is disconnected, neither the log nor the state of Quick Open creates
`.sinota/` in the folder left behind. Some file systems refuse to mount onto a folder which
is not empty.

## Context

- Specs: `spec/90-application-lifecycle.md` §2.1.2, `spec/95-persistence.md`
  (Workspace-Local UI State), `spec/96-file-reload.md` §4.2
- Code: `LogTarget::append` (`src/core/logging.rs`), `WorkspaceUiState::save_to_path`
  (`src/core/workspace_ui_state.rs`), `save_quick_open_ui_state` and its callers
  (`src/app/runtime/input_dispatch/autocomplete.rs`, `dialogs.rs`)
- Cause: both create the missing parent folders before every write. `ensure_workspace_dir`
  has already created `.sinota/log` when the workspace was opened.
- Reproduced: with the folder of the workspace replaced by an empty one, one log entry and
  one save of the UI state each create `.sinota` there.

## Acceptance Criteria

1. In both reproductions, the folder left behind stays empty.
2. While the folder of the log is missing, entries are dropped. Nothing is printed, as
   `eprintln!` would damage the display, and this does not count as the first failure, which
   is reported once.
3. Once the folder is back, later entries are written to the log file again.
4. Saving the UI state while `.sinota/` is missing shows no message and keeps the state in
   memory. The next save after the drive is back writes it.
5. Any other failure to write the log or the UI state is reported as before.
6. Opening a new workspace still creates `.sinota/log`, the log file and, on the first save,
   `ui_state.toml`.

## Tests

- Criteria 1 to 3 beside the tests of `LogTarget` in `src/core/logging.rs`.
- Criteria 1 and 4 beside the tests of the UI state.

## Out of Scope

- Keeping the dropped entries elsewhere.
- `startup-timing.log`, which is written right after the start.
