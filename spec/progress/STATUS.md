# Project Status

## Current

No work in progress.

## Next

Fix two reproduced backlog entries that can change content: "Undo after page
rename", then "Undo steps of a deleted page" (`spec/progress/BACKLOG.md`).

## Waiting for the user

- Run the full `./check.sh` before the next push.
- Test by hand: edit a page, change its file outside Sinota at once, and switch to a
  workspace with a broken `.sinota/mounts.toml`. The external version must be loaded,
  a conflict copy announced, and Undo must not bring back the local text.
- Test the cargo-deny install of `check-docker.sh`; agents have no access to Docker.
- Decisions: see the first section of the backlog.

## Blockers

None.
