# FIX-watch-unreadable-folder — Watch a workspace with an unreadable folder

Initiative: none · Risk: risky: file system events, differs between platforms

## Goal

Changes made outside Sinota are noticed although one subfolder cannot be read. Today, on
Linux, a single one in the workspace or in any mount ends the watching of all of them until
a restart, with nothing but a log entry. This affects every workspace or mount in the root of
an ext4 drive because of `lost+found`.

## Context

- Specs: `spec/96-file-reload.md` §4.2 (Folders which cannot be watched)
- Code: `create_watcher_with_debouncing`, `WatchedRoots::check` and `WatchedRoot::failed` in
  `src/core/file_watcher.rs`; tests in `file_watcher_reconnect_tests.rs`
- Root cause, reproduced with folders of mode 000 in the workspace root, `pages/`,
  `journals/` and a mount:
  - `add_watch` of `notify` 6.1.1 (`inotify.rs`) walks the tree and returns at the first folder
    which cannot be watched. The folders registered before it stay watched, the root of the
    tree always among them, and new subfolders in those are watched when they appear.
  - `create_watcher_with_debouncing` returns the error of any root, so no root is watched.
- A possible way: if watching a tree fails for a missing permission below its root, watch its
  direct subfolders one by one in the same way. `notify` follows links, so a link which
  leads back to a folder above must not make this endless. `ignore::WalkBuilder` recognises
  such loops; no new dependency is needed.

## Acceptance Criteria

1. With one or more unreadable subfolders at any depth, in the workspace, a mount or both,
   changes in all other folders are reported after the start, including folders beside and
   above the unreadable one and folders created later.
2. The same applies when `check` watches a root anew. It then counts as watched and is not
   watched anew again at the next check.
3. A subfolder which vanishes while the watches are set up is left out in the same way.
4. If a root cannot be watched at the start, for example because it is missing, the others
   and the configuration are watched. That root is tried again at the checks, and reported as
   changed once it is watched.
5. A root for which the system has no watches left (`ErrorKind::MaxFilesWatch`) is not walked
   again at every check, but only once another folder is at its path. The log names the cause.
6. A link loop beside an unreadable folder, or a link to an unreadable folder, neither hangs
   the start nor ends the watching.
7. Each folder left out is logged once per watching, without an alert.
8. Without unreadable folders, nothing changes, also not on Windows and macOS.

## Tests

- `file_watcher_reconnect_tests.rs`: criteria 1 to 4, 6 and the second check of criterion 2,
  with the existing `Unreadable`. `a_root_which_cannot_be_watched_does_not_affect_the_others`
  relies on the former behaviour of an unreadable subfolder and needs another cause, for
  example an unreadable root.
- Criterion 5 at the level of the decision, without exhausting the watches of the system.

## Out of Scope

- An unreadable folder inside a folder which is moved or copied into a watched one while
  Sinota runs (backlog).
- Watching a folder once its permissions are corrected.
- The `Rescan` event (backlog: "Changes lost in a flood of events").
