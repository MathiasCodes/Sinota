# Project Status

## Current

These fixes of backlog defects are implemented and wait for the tests by hand below: package
7, needless conflict copies and lost or repeated alerts; package 9, what was left on
disconnected drives; and folders which cannot be read, such as `lost+found`. The user has
passed the tests of all fixes before.

## Next

Nothing is planned. The next defects come from the backlog.

## Waiting for the user

- Test by hand on Linux, with a mount which has two folders with pages: take the read
  permission from one of them (`chmod 000`) and start Sinota. The workspace must open with
  the pages of the other one, and a warning must name the folder. Read the English and German
  text. Give the permission back (`chmod 755`) and start again: all pages must be there. If
  you have an ext4 drive, mount its root: it must open without a warning about `lost+found`.
- Test by hand on Linux, with a workspace in a Git repository of its own without a remote:
  commit it, take the read permission from a folder with pages (`chmod 000`), change another
  page and commit in Sinota. `git show --stat` must name only the changed page.
- Test by hand on Linux: create a folder `locked` in the workspace, take its permissions
  (`chmod 000`) and start Sinota. Change a page and a journal with another program: Sinota
  must show both changes after a few seconds. Repeat it with such a folder in a mount.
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
- Set `jobs = 4` under `[build]` in `~/.cargo/config.toml`, so that builds cannot
  exhaust the memory even if an agent forgets the limit in `AGENTS.md`.
- Before the next push, run the full `./check.sh` outside the agent sandbox.
- Test by hand: edit a page, wait for the autosave and change its file outside Sinota right
  after it. The page must show the external text, without a conflict copy. Do the same while
  typing on: one conflict copy must hold your text.
- Test by hand: edit page A, and before the autosave give its file, outside Sinota, a line
  `alias:: B`, where B is another page. One alert must name page and cause, and no conflict
  copy may appear while you type on. After the line is removed, A must show the external
  text and one conflict copy your latest text. Do it again and quit instead: one copy.
- Test by hand: make the terminal so low that the alert box shows only one of two alerts, for
  example with two pages as in the test before. After dismissing it, the other must appear.
- Test by hand: create a new page file outside Sinota with a line `alias:: B`, where B is
  another page. One warning must appear, and none after an unrelated line is added to
  `.gitignore`. After the file is deleted and created again, the warning must appear again.
- Test by hand: type in a page, go on typing over the moment of the autosave and end Sinota
  with `kill -9` right after it. The next start must recover the text, except what was typed
  in the last second, without a conflict copy.
- Test by hand: copy the file of page A, which has a block with an `id::` line, to page B
  outside Sinota. Edit B and wait until it is saved without the line. Then edit A, replace
  its file by one without the ID before the autosave, and quit. The file of B must hold the
  `id::` line, and the next start must report nothing about B.
- Run `./check-docker.sh` once; agents have no access to Docker. It has to install
  cargo-deny, and tests which rely on file permissions have to pass or skip as root.
- Decisions: see the first section of the backlog.

## Blockers

None.
