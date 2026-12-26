# Project Status

## Current

No work in progress.

## Next

Choose the next defect from `spec/progress/BACKLOG.md`; the first ones have the worst
effect.

## Waiting for the user

- Set `jobs = 4` under `[build]` in `~/.cargo/config.toml`, so that builds cannot
  exhaust the memory even if an agent forgets the limit in `AGENTS.md`.
- Run the full check before the next push: `CARGO_BUILD_JOBS=4 ./check.sh`.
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
- Test by hand: swap the file names of two pages with referenced blocks outside Sinota.
  Each page must show the text of its file. Edit both, wait for the autosave: the block
  references must still work and the `id::` lines must still be in the files.
- Test by hand: make the folder of a mount read-only, edit a page in it and a local page,
  and wait without typing. The local page must be saved and an alert must name the other.
  Make the folder writable again: the page must be saved without a further edit.
- Test by hand: edit a page and end Sinota with `kill -9` two seconds later. After the next
  start, the text must be there and be in the file a few seconds later without typing.
- Test by hand: create a page, type a text and end Sinota with `kill -9` within the first
  seconds. Create a file of that name with another text in `pages/`, then start Sinota.
  The file must stay as it is and a conflict copy must hold your text.
- Test the cargo-deny install of `check-docker.sh`; agents have no access to Docker.
- Decisions: see the first section of the backlog.

## Blockers

None.
