# FIX-mount-point — Recognise a disconnected drive by its mount point

Initiative: none · Risk: risky: decides whether text is written into the folder left behind;
depends on the platform

## Goal

On Linux and macOS, Sinota recognises a disconnected drive also if the folder left behind
holds files, so no unsaved text ends up where the drive hides it later.

## Context

- Specs: `spec/96-file-reload.md` §4.2 (Disconnected drive)
- Code: `disconnected_folder` and `is_workspace_disconnected`
  (`src/core/persistence/disconnected.rs`), `LoadedWorkspace` (`src/core/document.rs`) and
  the place in `src/core/persistence/load.rs` which creates it
- Cause: the folder left behind is told from the drive only by its content. For a mount, a
  single entry is enough to count as connected; for the workspace, half of the page files
  by name.
- Reproduced:
  - A mount leaves a folder which holds only `.directory`. The unsaved page is written there
    as a conflict copy, and the page disappears.
  - The workspace leaves a folder with one of its two pages. The unsaved page is saved there
    without an alert.
- The mount point of a folder is found from its canonical path: the highest folder above it,
  or itself, which has the same device number (`dev`) as the folder. If that is the root of
  the file system, there is none to note. The mount point is gone if it is missing, its
  metadata cannot be read, or it has the same device number as its parent folder.

## Acceptance Criteria

1. Loading a workspace notes the mount point of the workspace and of each configured mount,
   if there is one.
2. If a noted mount point is gone, `disconnected_folder` returns the folder of every page
   below it, and `is_workspace_disconnected` is true for the workspace, whatever the folder
   holds and whether or not a page with a known file is loaded from there.
3. Both reproductions write nothing into the folder left behind. The page stays loaded and
   unsaved, and the alert names the folder.
4. After the drive is back, the page is saved, also if the drive has another device number.
5. If nothing was noted, or the noted mount point still exists, the present rules decide.
   Windows behaves as before.
6. A folder in the root file system, and a workspace in a home folder on its own partition,
   are never taken for disconnected by the new rule.

## Tests

- The search for the mount point and the check whether it is gone, with device numbers given
  by the test, as tests cannot mount anything.
- Criteria 2 to 5 in `src/app/runtime/tests/disconnected_drive_tests.rs`: note an ordinary
  folder as the mount point, which then counts as gone.

## Out of Scope

- Windows, and bind mounts within one file system.
- Which folder is a target for moving or switching (`FIX-disconnected-target`).
