# FIX-watch-reconnected-drive — Watch a reconnected drive again

Initiative: none · Risk: risky: depends on the platform; can remove pages from the document

Requires `FIX-mount-point`: otherwise the scan after a disconnection can take the pages of a
mount for deleted if the folder left behind holds a file.

## Goal

After a drive is connected again, Sinota loads what was changed there in the meantime and
notices further changes, without a restart.

## Context

- Specs: `spec/96-file-reload.md` §4.2, `spec/147-mountable-markdown-directories.md` §8
- Code: `FileWatcher::new`, `create_watcher_with_debouncing` (`src/core/file_watcher.rs`),
  `LoadedWorkspace::folder_id_of` (`src/core/document.rs`), `handle_folder_events`
  (`src/app/runtime/background_tick.rs`)
- Cause: on Linux, the kernel ends every watch below a mount point when it is unmounted.
  `notify` 6.1.1 passes on no event for this (`IN_UNMOUNT`, `IN_IGNORED`). Each root is
  watched only once, when the watcher is created.
- Reproduced with a mount whose folder is removed and created again, which ends the watch the
  same way: neither the file written there nor a later change of it is reported.

## Acceptance Criteria

1. The thread of the watcher checks every two seconds whether another folder is at the path
   of the workspace or of a mount than the one watched. On Unix, device and inode tell; on
   Windows, a folder which was missing at an earlier check and exists now.
2. It then watches the new folder and afterwards reports `FolderChanged` for the root, so
   that no change is missed between the two. If watching fails, the next check tries again.
3. After the reproduction, a file changed in the meantime is loaded, a new one is imported,
   and later changes are reported again. This applies to a mount and to the workspace.
4. While the drive is disconnected, no page is removed and nothing is written. No page is
   loaded again or imported from the folder left behind either, whatever it holds, and no
   file there becomes the base of a page with unsaved text (`handle_modified_page_event` in
   `background_tick.rs` does not check this yet). Once the drive is back, criterion 3 holds.
5. If nothing changes, the check reports nothing and sets up no watch.
6. `shutdown` and dropping the watcher end the thread at once, not only at the next check.
7. The other roots and the configuration directory stay watched throughout.

## Tests

- Criteria 1 to 3 and 5 to 7 in `src/core/file_watcher.rs`, with real folders as in the
  reproduction; the interval can be given by the test. Wait for events with a time limit, not
  for a fixed time.
- Criterion 4 in `src/app/runtime/tests/disconnected_drive_tests.rs`.
- By hand with a real USB drive after the commit, as tests cannot unmount anything.

## Out of Scope

- Handling `Rescan` after a flood of events (backlog).
- A mount whose folder is missing when the workspace is opened.
