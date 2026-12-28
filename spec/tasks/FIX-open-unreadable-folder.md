# FIX-open-unreadable-folder — Open a workspace with an unreadable folder

Initiative: none · Risk: risky: persistence, file permissions differ between platforms

## Goal

A workspace opens although a subfolder of a mount or of the journals cannot be read. Today
one such folder, for example `lost+found` in the root of an ext4 drive which is a mount,
makes opening fail with "Permission denied", and no page can be reached.

## Context

- Specs: `spec/95-persistence.md` §2.1 (File discovery), `spec/147` §4.2
- Root cause: `load_from_dir` (`src/core/persistence/load.rs`) returns the error of
  `read_dir` for every folder it descends into. Reproduced with folders of mode 000 in a
  mount and in `journals/`. In `pages/` and the workspace root, it does not descend.
- While Sinota runs, such folders are already left out (`collect_page_files` in
  `page_places.rs`).
- `LoadedWorkspace` (`src/core/document.rs`) already carries what loading has found out, such
  as `mount_points`. `take_over_fallbacks` (`src/app/runtime/recovery_store.rs`) shows
  notices with `show_notice` after a start and after a workspace switch.

## Acceptance Criteria

1. With an unreadable subfolder in a mount or below the journals directory, at any depth,
   the workspace opens with all other pages, at the start and on a workspace switch.
2. One warning names all such folders and says that their pages are not loaded until the
   permissions are corrected and the workspace is opened again. It is a persistent alert, in
   English and German, and the log names each folder. If there are many, the alert names the
   first three and the number of the others.
3. `lost+found`, `System Volume Information` and `$RECYCLE.BIN` and folders below them cause
   no alert, only a log entry. The Windows names are compared without regard to case.
4. A folder excluded by `.gitignore`, and the asset folder of a mount, cause neither.
5. If the journals, pages or workspace directory or the root of a mount cannot be read, or if
   the error is not a missing permission, opening fails as today.
6. Unsaved text in the recovery artifact of a page whose file lies in an unreadable folder is
   not lost and not written over that file: the page is recovered, saving it fails or is
   blocked with an alert, and the text stays until the folder can be read again.

## Tests

- `load.rs`: criteria 1, 3, 4 and 5 with folders of mode 000 (`#[cfg(unix)]`; skip if the
  folder can be read all the same, as by root; restore the mode on drop, see `Unreadable` in
  `file_watcher_reconnect_tests.rs`).
- Runtime: the alert after a start and after a switch, with one and with five folders; none
  for `lost+found`; criterion 6 through to the save.

## Out of Scope

- The file watcher (`FIX-watch-unreadable-folder`).
- Single page files which cannot be read (backlog: "One broken file keeps a workspace
  closed").
- Loading the pages when the permissions are corrected while Sinota runs.
