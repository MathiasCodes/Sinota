# Project Status

## Current

The fixes of package 9, what was left on disconnected drives, are implemented and wait for
the tests by hand below. The tests which need no drive run automatically
(`tests/user_scenarios_pty/`). The user has passed the tests of all fixes before.

## Next

Proposed to the user: automate the tests with a USB drive on Linux with private mounts, then
try a virtual drive on Windows in CI.

## Waiting for the user

- Test by hand with a USB drive on Linux: mount it, open a workspace on it, edit a page and
  unmount the drive before the autosave. Then put any page file of the workspace into the
  folder left behind (`pages/`). An alert must name the folder, and the file there must stay
  as it is. After the drive is mounted again, the page must be saved on it. If the desktop
  removes the folder on unmounting, mount the drive by hand to a folder of your own.
- Test by hand: quit Sinota with a workspace on a USB drive open, remove the drive and start
  again. Sinota must ask before it creates a workspace there. Connect the drive and press
  `Enter`: the workspace must open with its pages. Read the English and German text.
- Test by hand: edit a page of a workspace with at least three pages on a USB drive, remove
  the drive before the autosave and quit. Mount it at another path, or give it another drive
  letter on Windows, and open the workspace there. The text must be recovered, and a notice
  must give the former path.
- Test by hand on Linux and Windows: open a workspace in a subfolder of a USB drive and remove
  the drive. Change one page file and add another on a second computer, or on this one with
  the drive mounted elsewhere. Connect the drive at its former place: within a few seconds,
  both must appear without a restart, and so must a later change. Repeat it with a mount
  whose folder is on the drive.
- Test by hand on Windows: remove a drive which holds the folder of a mount, then move a page
  into a folder on it and switch to that folder. Both dialogs must name the disconnected
  folder. Switching between connected workspaces must work as before.
- Test by hand: open a workspace on a USB drive with a mount on the computer, open a page of
  the mount and remove the drive. Pasting text into the page must work, and Undo must take it
  back in one step. Pasting an image must only show an alert. The folder left behind, if
  there is one, must stay empty.
- Before the next push, run the full `./check.sh` outside the agent sandbox.
- Run `./check-docker.sh` once; agents have no access to Docker. It has to install
  cargo-deny, and tests which rely on file permissions have to pass or skip as root.
- Decisions: see the first section of the backlog.

## Blockers

None.
