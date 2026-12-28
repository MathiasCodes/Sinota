# Project Status

## Current

Package 7 of the backlog defects, needless conflict copies and lost or repeated alerts, is
analysed and specified. Its task files are in `spec/tasks/`; none is implemented yet. The
user has passed the tests by hand of all fixes before it.

## Next

Implement the tasks of package 7 in this order, each as a simple bugfix:

1. `FIX-own-save-event`
2. `FIX-copy-if-loadable`
3. `FIX-lost-notice`
4. `FIX-rejected-file-warning`
5. `FIX-recovery-own-save`
6. `FIX-exit-returned-id`

After it, the user decides on package 9, what is left on disconnected drives.

## Waiting for the user

- Set `jobs = 4` under `[build]` in `~/.cargo/config.toml`, so that builds cannot
  exhaust the memory even if an agent forgets the limit in `AGENTS.md`.
- Before the next push, run the full `./check.sh` outside the agent sandbox.
- Run `./check-docker.sh` once; agents have no access to Docker. It has to install
  cargo-deny, and tests which rely on file permissions have to pass or skip as root.
- Decisions: see the first section of the backlog.

## Blockers

None.
