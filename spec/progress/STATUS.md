# Project Status

## Current

No work in progress.

## Next

Reproduce three backlog entries that can change content, and fix those which are
confirmed: "Merge undo after page rename", "Workspace switch with two conflicts"
and "Undo steps of a deleted page" (`spec/progress/BACKLOG.md`).

## Waiting for the user

- Run the full `./check.sh` before the next push. The first CI run after it also
  compiles the Windows branch of `link_open.rs`, which was changed but only read.
- Test the cargo-deny install of `check-docker.sh`; agents have no access to Docker.
- Decisions: see the first section of the backlog.

## Blockers

None.
