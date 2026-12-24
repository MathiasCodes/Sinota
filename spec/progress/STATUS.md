# Project Status

## Current

No work in progress.

## Next

Fix three reproduced backlog entries that can lose or change content: "Rename
overwrites an external change", "Pages saved to another path than loaded", then
"Undo steps of a deleted page" (`spec/progress/BACKLOG.md`).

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
- Test the cargo-deny install of `check-docker.sh`; agents have no access to Docker.
- Decisions: see the first section of the backlog.

## Blockers

None.
