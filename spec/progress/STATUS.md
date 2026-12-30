# Project Status

## Current

The fixes of package 9, what was left on disconnected drives, are implemented and wait for
the tests by hand below. What can be tested on Linux runs automatically
(`tests/user_scenarios_pty/`). The user has passed the tests of all fixes before.

The scenarios with a drive have been extended to Windows, with a virtual disk in the CI
(`spec/tasks/DOC-1-windows-drive-tests.md`). They have never run there.

## Next

Correct what the first run on Windows shows. Once all its scenarios pass, delete the tests by
hand on Windows below and the task file.

## Waiting for the user

- Push, so that the CI runs the scenarios on Windows.
- Run `cargo test -j 4 --test user_scenarios_pty` outside the agent sandbox. The new scenario
  for the dialogs has not run with a real drive. None may be reported as skipped.
- Read the English and German text of the dialog which asks before a new workspace is created
  at a start without the drive (`confirm_missing_message` in `locales/`).
- Test by hand on Windows: quit Sinota with a workspace on a USB drive open, remove the drive
  and start again. Sinota must ask before it creates a workspace there. Connect the drive and
  press `Enter`: the workspace must open with its pages.
- Test by hand on Windows: open a workspace on a USB drive with a mount on the computer, open
  a page of the mount and remove the drive. Pasting text into the page must work, and Undo
  must take it back in one step. Pasting an image must only show an alert.
- Test by hand on Windows: edit a page of a workspace with at least three pages on a USB
  drive, remove the drive before the autosave and quit. Give it another drive letter and open
  the workspace there. The text must be recovered, and a notice must give the former path.
- Test by hand on Windows: open a workspace in a subfolder of a USB drive and remove the
  drive. Change one page file and add another on a second computer. Connect the drive with
  its former letter: within a few seconds, both must appear without a restart, and so must a
  later change. Repeat it with a mount whose folder is on the drive.
- Test by hand on Windows: remove a drive which holds the folder of a mount, then move a page
  into a folder on it and switch to that folder. Both dialogs must name the disconnected
  folder. Switching between connected workspaces must work as before.
- Before the next push, run the full `./check.sh` outside the agent sandbox.
- Run `./check-docker.sh` once; agents have no access to Docker. It has to install
  cargo-deny, and tests which rely on file permissions have to pass or skip as root.
- Decisions: see the first section of the backlog.

## Blockers

None.
