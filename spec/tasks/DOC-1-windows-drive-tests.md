# DOC-1 — Test disconnected drives on Windows in CI

Initiative: none · Risk: risky: depends on platform-specific behaviour (virtual disks, console)

## Goal

The hand tests with a USB drive which `spec/progress/STATUS.md` lists for Windows run in
the existing Windows job of the CI, with the real program and a virtual drive. The program
itself does not change, so its version stays.

## Context

- Specs: `spec/100-ui-integration-testing.md` §8.3, `spec/96-file-reload.md` §4.2,
  `spec/95-persistence.md` §10.4, `spec/97-workspace-management.md`,
  `spec/70-clipboard-integration.md` §5.5 and §6
- Code: `tests/user_scenarios_pty/`
- The shared CI workflow already runs `cargo test` on `windows-latest`, where the user is
  an elevated administrator. It needs no change.

## Acceptance Criteria

1. The scenarios with a drive are the same on Linux and Windows, with two exceptions: only
   Linux can leave a folder behind, and only Windows pastes an image, which needs a display
   on Linux.
2. On Windows, a drive is a virtual disk with a file system of its own. It gets a drive
   letter once its files are complete; disconnecting takes the letter away and ends the
   file system.
3. Pasting text and an image on Windows goes through the clipboard of the system.
4. A scenario covers the dialogs for moving a page and switching the workspace, also on Linux.
5. On Windows, the scenarios only run in GitHub Actions or if `SINOTA_TEST_DRIVES` is set:
   they use fixed drive letters, the clipboard and administrator rights. Otherwise they say
   that they are skipped. A drive letter which is in use is never touched.
6. The tests on Linux pass as before.

## Tests

- The scenarios themselves. They pass once the Windows job of the CI has run them.

## Out of Scope

- The scenarios without a drive on Windows.
- Changes of the program. A defect which a scenario finds becomes a task of its own.
