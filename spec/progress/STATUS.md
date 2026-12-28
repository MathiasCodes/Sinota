# Project Status

## Current

All fixes of package 6 of the backlog defects, block IDs and open code fences, are
implemented. They and the fixes for the last code review wait for the tests by hand below.

## Next

After the tests by hand, the user decides on the next packages of backlog defects:

7. Needless conflict copies and lost or repeated alerts
9. What is left on disconnected drives

## Waiting for the user

- Set `jobs = 4` under `[build]` in `~/.cargo/config.toml`, so that builds cannot
  exhaust the memory even if an agent forgets the limit in `AGENTS.md`.
- Before the tests by hand, build the release again (`cargo build --release --locked -j 4`):
  the present `target/release/sinota` lacks the fixes of package 6.
- Before the next push, run the full `./check.sh` outside the agent sandbox.
- Test by hand: add `pages/Hidden.md` to `.gitignore` of the workspace, create that file
  with a text and start Sinota. Follow a link `[[Hidden]]` and type at once. The file must
  stay as it is, a conflict copy must hold your text and a warning must name both. Without
  typing, the page must show the file after a few seconds, without a copy.
- Test by hand, with a mount on a USB drive: open a page of it, unmount the drive while
  Sinota runs and type into the page. The page must stay, an alert must name the page and
  the folder, and the folder left behind must stay empty. Mount the drive again: after a
  few seconds the file must hold your text, without a conflict copy.
- Test by hand: open the block excerpt of a block which has siblings (`Ctrl+K e`), and
  press Shift+Down with its first block selected. Nothing more may be selected. Press
  Delete, then Undo and Redo: the text must come back and go again, and the siblings must
  still be on the page.
- Test by hand, with a mount which has a folder with pages: edit one of them and rename
  the folder outside Sinota at once. The pages must stay with your text and Undo, no
  warning may appear, and the edit must be saved in the renamed folder. Then move the
  folder out of the mount: its pages must disappear. If possible, repeat it on Windows and
  there also rename a folder only in case.
- Test by hand: create a file in a subfolder of `pages/` and one in the workspace root
  while Sinota runs. Only the second may appear in Quick Open.
- Test by hand: edit a page, change its file outside Sinota at once, and switch to a
  workspace with a broken `.sinota/mounts.toml`. The external version must be loaded,
  a conflict copy announced, and Undo must not bring back the local text.
- Test by hand: edit a block with a link to another page, rename that page, go back
  and use Undo and Redo. The link must keep the new name. After a restart, links in
  pages which were not opened must have the new name too.
- Test by hand: open the rename dialog of a page, change its file outside Sinota, then
  confirm the new name. If the change was not loaded before, the page must show the
  external version under the new name, and a conflict copy must hold the old one.
- Test by hand: edit and rename a page whose file is in the workspace root. The file must
  change there, and no conflict copy may appear. Then move a journal file to a year
  folder (`journals/2026/`) outside Sinota and edit that day. The moved file must change.
- Test by hand: edit page A, then delete blocks on page B, delete B and create it again
  with Quick Open. Undo must not change the new B and must still undo the edit on A.
- Test by hand: edit a page with `/` in its name and wait for the autosave. Quick Open
  must show it only once. Then change its file outside Sinota; the page must follow.
- Test by hand: rename the file of a page with a referenced block outside Sinota. Quick
  Open must show only the new name, and the block reference must still work.
- Test by hand: copy the file of a page with a referenced block outside Sinota, open the copy
  and type into that block. Wait for the autosave, then delete the original file. The cursor
  and your text must stay, the block reference must lead to the copy, and a few seconds later
  the `id::` line must be in its file.
- Test by hand: swap the file names of two pages with referenced blocks outside Sinota.
  Each page must show the text of its file. Edit both, wait for the autosave: the block
  references must still work and the `id::` lines must still be in the files.
- Test by hand: make the folder of a mount read-only, edit a page in it and a local page,
  and wait without typing. The local page must be saved and an alert must name the other.
  Make the folder writable again: the page must be saved without a further edit.
- Test by hand: edit a page and end Sinota with `kill -9` two seconds later. After the next
  start, the text must be there and be in the file a few seconds later without typing.
- Test by hand: edit two pages with referenced blocks, end Sinota with `kill -9` two seconds
  later and swap the names of their files. After the next start, each page must show the text
  of its file, two conflict copies must hold your text, and the block references must work.
- Test by hand: edit `README.md` in the workspace root, end Sinota with `kill -9` two
  seconds later and add `README.md` to `.gitignore`. After the next start, your text must be
  in that file a few seconds later, and `pages/` must hold no conflict copy.
- Test by hand: open a workspace on a USB drive, edit a page, unplug the drive at once and
  quit after a few seconds. A message must name a file on your computer. Start Sinota
  without the drive: if it opens an empty workspace at the same path, a warning must name
  the file again. Quit and connect the drive. If the system uses another path for it now,
  delete the folder left behind and connect it again. Start Sinota and, if another
  workspace opens, choose this one in the workspace switcher: the text must be there, and
  in the page a few seconds later.
- Test by hand: while Sinota runs, add `pages/Later.md` to `.gitignore` of the workspace and
  create that file. It must not appear in Quick Open. Remove the line again: after a few
  seconds the page must appear without a restart.
- Test by hand: open the dialog which moves a page to another workspace, change the file of
  the page outside Sinota and confirm at once. The dialog must stay open and name the
  page, the file must keep the external text and nothing may appear in the other
  workspace. If the change was loaded first, the move takes the external text along.
- Test by hand: create a page, type a text and end Sinota with `kill -9` within the first
  seconds. Create a file of that name with another text in `pages/`, then start Sinota.
  The file must stay as it is and a conflict copy must hold your text.
- Test by hand, if possible on Windows and there also on a network drive: change only the
  case of a page name in the rename dialog. The file must get the new spelling, and no
  warning or conflict copy may appear.
- Test by hand: click on the result of a query block. In Select mode the block must be
  selected, in Edit mode its query text must appear with the cursor at the start.
- Test by hand: type ` ```rust ` and a line of code into a block without closing the snippet
  and give the block a child. Copy and paste it in Select mode: the copy must have the child
  too. Then press Backspace at the start of a code block behind a block with text: the
  opening fence must stay on a line of its own, and Undo must restore both blocks.
- Test by hand: add a line `- item` with Shift+Enter to a block which another block refers to,
  and wait for the autosave. In the file, the `id::` line must stand before `- item`. After a
  restart, `item` must be a block of its own, and the reference must show the first block.
- Run `./check-docker.sh` once; agents have no access to Docker. It has to install
  cargo-deny, and tests which rely on file permissions have to pass or skip as root.
- Decisions: see the first section of the backlog.

## Blockers

None.
